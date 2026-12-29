use std::ops::{Add, Deref, Index, IndexMut};
use std::rc::Rc;

pub struct Slots(pub [u8; 2]);
impl Index<usize> for Slots {
    type Output = u8;
    fn index(&self, i: usize) -> &u8 { &self.0[i] }
}
impl IndexMut<usize> for Slots {
    fn index_mut(&mut self, i: usize) -> &mut u8 {
        &mut self.0[if cfg!(feature = "changed") { 1 - i } else { i }]
    }
}
pub fn read_slot(s: &Slots) -> u8 { s[0] }
pub fn write_slot(s: &mut Slots) { s[0] = 7; }
pub fn write_array(s: &mut [u8; 2]) { s[0] = 7; }

pub struct Page(pub [u8; 2]);
impl Deref for Page {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        if cfg!(feature = "changed") { &self.0[1..] } else { &self.0 }
    }
}
pub fn checksum(s: &[u8]) -> u8 { s.iter().sum() }
pub fn page_checksum(p: &Page) -> u8 { checksum(p) }
pub fn raw_checksum(p: &Page) -> u8 { checksum(&p.0) }

pub struct Ring(pub u8);
pub struct Cursor(pub Option<u8>);
impl IntoIterator for Ring {
    type IntoIter = Cursor;
    type Item = u8;
    fn into_iter(self) -> Cursor { Cursor(Some(self.0)) }
}
impl Iterator for Cursor {
    type Item = u8;
    fn next(&mut self) -> Option<u8> {
        self.0.take().map(|x| if cfg!(feature = "changed") { x + 1 } else { x })
    }
}
pub fn drain_ring(r: Ring) -> u8 { let mut n = 0; for x in r { n += x; } n }
pub fn drain_bytes(r: &[u8]) -> u8 { let mut n = 0; for x in r { n += x; } n }

pub trait Policy { fn budget(&self) -> u8 { if cfg!(feature = "changed") { 6 } else { 4 } } }
pub struct DefaultQueue;
pub struct FastQueue;
impl Policy for DefaultQueue {}
impl Policy for FastQueue { fn budget(&self) -> u8 { 8 } }
pub fn default_budget(q: &DefaultQueue) -> u8 { q.budget() }
pub fn fast_budget(q: &FastQueue) -> u8 { q.budget() }

pub struct Count(pub u8);
impl Add for Count { type Output = Self; fn add(self, rhs: Self) -> Self { Count(self.0 + rhs.0) } }
pub fn combine(a: Count, b: Count) -> Count { a + b }
pub fn combine_builtin(a: u8, b: u8) -> u8 { a + b }

pub enum Op { Read, Write, #[cfg(feature = "new_variant")] Flush }
pub fn strict(op: Op) -> u8 { match op { Op::Read => 1, Op::Write => 2 } }
pub fn fallback(op: Op) -> u8 { match op { Op::Read => 1, _ => 0 } }
pub struct Work { pub seq: u64, pub local: Rc<u8> }
fn require_send<T: Send>(_: T) {}
pub fn field_job(w: Work) { require_send(move || w.seq); }
#[cfg(feature = "require_whole_send")]
pub fn whole_job(w: Work) { require_send(move || w); }

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn slot_paths() { let mut s = Slots([2,3]); assert_eq!(read_slot(&s),2); write_slot(&mut s); assert_eq!(s.0, if cfg!(feature="changed") {[2,7]} else {[7,3]}); let mut a = [2,3]; write_array(&mut a); assert_eq!(a,[7,3]); }
    #[test] fn page_paths() { let p = Page([2,3]); assert_eq!(page_checksum(&p),if cfg!(feature="changed") {3} else {5}); assert_eq!(raw_checksum(&p),5); }
    #[test] fn ring_paths() { assert_eq!(drain_ring(Ring(4)),if cfg!(feature="changed") {5} else {4}); assert_eq!(drain_bytes(&[4]),4); }
    #[test] fn budget_paths() { assert_eq!(default_budget(&DefaultQueue),if cfg!(feature="changed") {6} else {4}); assert_eq!(fast_budget(&FastQueue),8); }
    #[test] fn add_paths() { assert_eq!(combine(Count(2),Count(3)).0,5); assert_eq!(combine_builtin(2,3),5); }
}
