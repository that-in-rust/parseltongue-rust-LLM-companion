//! Forward may-liveness for owned guards on normal MIR control flow (REQ-RUST-271).
use parseltongue_core_row_types::is_guard_type_name;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque, hash_map::Entry};

pub(super) struct GuardCall<'a> {
    pub callee: &'a str,
    pub types: BTreeSet<&'a str>,
}

#[derive(Clone, Default)]
struct State<'a> {
    // Keep distinct places even when two locks have the same type.
    live: BTreeMap<&'a str, &'a str>,
    released: bool,
}

impl<'a> State<'a> {
    fn join(&mut self, incoming: &Self) -> bool {
        let previous = (self.live.len(), self.released);
        self.live.extend(&incoming.live);
        // Only claim a prior release when every path has seen one.
        self.released &= incoming.released;
        previous != (self.live.len(), self.released)
    }

    fn transfer(
        &mut self,
        statement: &'a str,
        locals: &'a HashMap<String, String>,
    ) -> Option<GuardCall<'a>> {
        if let Some(place) = drop_place(statement) {
            self.released |= self.live.remove(place).is_some();
            return None;
        }
        let (dest, rhs) = statement.split_once(" = ")?;
        let callee = rhs
            .rsplit_once(" -> ")
            .and_then(|(expr, _)| call_target(expr));
        let explicit_drop = callee.is_some_and(|name| {
            name.starts_with("std::mem::drop::<") || name.starts_with("core::mem::drop::<")
        });
        // rustc can print "drop(copy _2)" for a non-Copy guard after
        // elaborating drops. Both by-value forms transfer ownership. A
        // borrowed operand has a distinct place and never enters live.
        // MIR constructs Some as an aggregate, without a call terminator.
        // Carry the acquired type through the wrapper and subsequent moves.
        // A declared Option<Guard> alone could be None.
        let mut transferred = None;
        for operand in rhs.split("move ").skip(1).chain(rhs.split("copy ").skip(1)) {
            self.live.retain(|place, ty| {
                let moved = operand
                    .strip_prefix(*place)
                    .is_some_and(|tail| tail.is_empty() || tail.starts_with([',', ';', ')', ' ']));
                self.released |= moved && explicit_drop;
                if moved && callee.is_none() {
                    transferred = Some(*ty);
                }
                !moved
            });
        }
        let call = callee
            .filter(|_| !explicit_drop && (!self.live.is_empty() || self.released))
            .map(|callee| GuardCall {
                callee,
                types: self.live.values().copied().collect(),
            });
        self.live.remove(dest);
        if let Some(ty) = locals
            .get(dest)
            .map(String::as_str)
            .filter(|ty| is_guard_type_name(ty))
            .or_else(|| projected_guard_type(dest))
            .or(transferred)
        {
            self.live.insert(dest, ty);
        }
        call
    }
}

pub(super) fn projected_guard_type(place: &str) -> Option<&str> {
    let (_, ty) = place
        .strip_prefix('(')?
        .strip_suffix(')')?
        .split_once(": ")?;
    is_guard_type_name(ty).then_some(ty)
}

pub(super) fn drop_place(statement: &str) -> Option<&str> {
    let (place, _) = statement.strip_prefix("drop(")?.rsplit_once(") -> ")?;
    Some(place)
}

// Strip the balanced argument list, preserving () and fn(...) in generics.
fn call_target(expr: &str) -> Option<&str> {
    let mut depth = 0;
    for (index, ch) in expr.char_indices().rev() {
        match ch {
            ')' => depth += 1,
            '(' if depth == 1 => return Some(expr[..index].trim()),
            '(' => depth -= 1,
            _ => {}
        }
    }
    None
}

#[derive(Default)]
struct Block<'a> {
    statements: Vec<(usize, &'a str)>,
    successors: Vec<&'a str>,
}

impl<'a> Block<'a> {
    fn push(&mut self, index: usize, statement: &'a str) {
        self.statements.push((index, statement));
        if let Some((_, targets)) = statement.rsplit_once(" -> ") {
            self.successors.extend(
                targets
                    .split("unwind")
                    .next()
                    .unwrap_or_default()
                    .split(|ch: char| !ch.is_ascii_alphanumeric())
                    .filter(|s| s.starts_with("bb")),
            );
        }
    }

    // ElaborateDrops emits "switchInt(flag) -> [0: continuation,
    // otherwise: drop_block]". At the continuation the place is dead
    // whether it was moved earlier or dropped on this edge.
    fn conditional_drop(&self, blocks: &HashMap<&str, Self>) -> Option<&'a str> {
        let [skip, drop] = self.successors.as_slice() else {
            return None;
        };
        let (_, switch) = self.statements.last()?;
        if !switch.starts_with("switchInt(") || !switch.contains("-> [0: ") {
            return None;
        }
        let block = blocks.get(drop)?;
        let [(_, statement)] = block.statements.as_slice() else {
            return None;
        };
        if block.successors.first() != Some(skip) {
            return None;
        }
        drop_place(statement)
    }
}

// A poll starts at state 0. Feed suspended ownership back to the matching
// resume arm instead of sending fresh captures down every bb0 switch edge.
fn link_coroutine_resumes<'a>(blocks: &mut HashMap<&'a str, Block<'a>>) {
    let Some(entry) = blocks.get_mut("bb0") else {
        return;
    };
    let Some((_, switch)) = entry.statements.last() else {
        return;
    };
    let Some((_, targets)) = switch.split_once(" -> [") else {
        return;
    };
    let arms: HashMap<_, _> = targets
        .trim_end_matches("];")
        .split(", ")
        .filter_map(|arm| arm.split_once(": "))
        .collect();
    let Some(&start) = arms.get("0") else { return };
    entry.successors = vec![start];
    for block in blocks.values_mut() {
        if !block.successors.is_empty() {
            continue;
        }
        for (_, statement) in &block.statements {
            if let Some((_, state)) = statement
                .strip_prefix("discriminant(")
                .and_then(|s| s.strip_suffix(';'))
                .and_then(|s| s.split_once(") = "))
                && !matches!(state, "0" | "1" | "2")
                && let Some(&resume) = arms.get(state)
            {
                block.successors.push(resume);
            }
        }
    }
}

fn parse_guard_blocks<'a>(
    body: &[&'a str],
    locals: &'a HashMap<String, String>,
) -> (State<'a>, HashMap<&'a str, Block<'a>>) {
    let mut initial = State::default();
    for (arg, ty) in super::parse_mir_signature_arg_locals(body[0]) {
        if is_guard_type_name(&ty)
            && let Some((place, ty)) = locals.get_key_value(&arg)
        {
            initial.live.insert(place, ty);
        }
    }

    let mut blocks = HashMap::new();
    let mut current = None;
    for (index, line) in body.iter().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        let statement = line
            .rsplit_once(" //")
            .map_or(line, |(stmt, _)| stmt.trim_end());
        if let Some(label) = statement
            .strip_suffix(": {")
            .filter(|s| s.starts_with("bb"))
        {
            current = Some(blocks.entry(label).or_insert_with(Block::default));
        } else if statement == "}" {
            current = None;
        } else if let Some(block) = current.as_deref_mut() {
            block.push(index, statement);
        } else if let Some((_, place)) = statement
            .strip_prefix("debug ")
            .and_then(|s| s.split_once(" => "))
            && let Some(place) = place.strip_suffix(';')
            && (place.starts_with("((*_") || place.starts_with("(_1."))
            && let Some(ty) = projected_guard_type(place)
        {
            // Captures exist on entry. Coroutine variant fields are instead
            // initialized by assignments on the path to the suspension.
            initial.live.insert(place, ty);
        }
    }

    if body[0].contains("Pin<&mut {async") {
        link_coroutine_resumes(&mut blocks);
    }
    (initial, blocks)
}

/// Solve to a fixed point before the collector emits any rows. Revisiting a
/// loop updates the same source line, so each call produces at most one row.
pub(super) fn analyze<'a>(
    body: &[&'a str],
    locals: &'a HashMap<String, String>,
) -> HashMap<usize, GuardCall<'a>> {
    let mut calls = HashMap::new();
    if !body.iter().any(|line| {
        line.contains("Guard")
            || line.contains("Permit")
            || line.contains("Ref<")
            || line.contains("RefMut<")
    }) {
        return calls;
    }
    let (initial, blocks) = parse_guard_blocks(body, locals);
    let mut entries = HashMap::from([("bb0", initial)]);
    let mut queue = VecDeque::from(["bb0"]);
    while let Some(label) = queue.pop_front() {
        let Some(block) = blocks.get(label) else {
            continue;
        };
        let mut state = entries[label].clone();
        for &(index, statement) in &block.statements {
            if let Some(call) = state.transfer(statement, locals) {
                calls.insert(index, call);
            } else {
                calls.remove(&index);
            }
        }
        if let Some(place) = block.conditional_drop(&blocks) {
            state.released |= state.live.remove(place).is_some();
        }
        for &next in &block.successors {
            let changed = match entries.entry(next) {
                Entry::Occupied(mut entry) => entry.get_mut().join(&state),
                Entry::Vacant(entry) => {
                    entry.insert(state.clone());
                    true
                }
            };
            if changed {
                queue.push_back(next);
            }
        }
    }
    calls
}
