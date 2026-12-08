"""Render the narrated 180-second film from replay.py's receipt (macOS)."""
import argparse
import bisect
import json
import re
import subprocess as sp
import wave
from pathlib import Path
from functools import lru_cache
from PIL import Image, ImageDraw, ImageFont

ap=argparse.ArgumentParser(description=__doc__)
ap.add_argument('receipt',type=Path); ap.add_argument('work',type=Path); ap.add_argument('--out',type=Path,required=True); ap.add_argument('--preview',action='store_true')
a=ap.parse_args(); d=a.work.resolve(); d.mkdir(parents=True,exist_ok=True); out=a.out.resolve(); v=Path(__file__).resolve().parent
story=json.loads((v/'story.json').read_text()); events=json.loads(a.receipt.read_text())['events']; assert sum(x['seconds'] for x in story)==180
W,H=1600,900; FPS=25; SR=48000
bg='#101920'; panel='#131f29'; line='#354754'; ink='#edf4f1'; subdued='#abc1c9'; aqua='#69e2be'; ochre='#ffca73'; red='#ff9a82'; blue='#9ad6fa'
@lru_cache(None)
def font(n,mono=False,bold=False):return ImageFont.truetype('/System/Library/Fonts/'+('Menlo.ttc' if mono else 'HelveticaNeue.ttc'),n,index=int(bold))
def wrap(text,ft,width):
    lines=['']
    for word in text.split():
        s=(lines[-1]+' '+word).strip()
        if ft.getlength(s)>width:lines.append(word)
        else:lines[-1]=s
    return lines

def ff(cmd):sp.run(['ffmpeg','-nostdin','-hide_banner','-loglevel','error','-y',*map(str,cmd)],check=True)
def getpcm(i,j,words):
    p=d/f'voice{i}-{j}.aiff'
    # Regenerate cached voice if text changed.
    note=p.with_suffix('.txt')
    if not note.exists() or note.read_text()!=words or not p.exists():
        sp.run(['say','-v','Samantha','-r','174','-o',str(p),words],check=True);note.write_text(words)
    return sp.check_output(['ffmpeg','-nostdin','-loglevel','error','-i',str(p),'-f','s16le','-ar',str(SR),'-ac','1','-'])

def stamp(sec):
    ms=round(sec*1000);return f'{ms//3600000:02}:{ms//60000%60:02}:{ms//1000%60:02}.{ms%1000:03}'
subtitles=[]; relative=[]; start=0
with wave.open(str(d/'narration.wav'),'wb') as w:
    w.setparams((1,2,SR,0,'NONE','not compressed'))
    for i,s in enumerate(story):
        dur=s['seconds']; chunks=[getpcm(i,j,z) for j,z in enumerate(s['speech'])]; lengths=[len(c)/(2*SR) for c in chunks]; pad=.40; pause=.50
        # Leave comfortable reading time without stretching chapter lengths.
        factor=max(1,sum(lengths)/(dur-pad-pause-.50)); assert factor<1.33,(i,factor)
        if factor>1:
            chunks=[sp.run(['ffmpeg','-loglevel','error','-f','s16le','-ar',str(SR),'-ac','1','-i','pipe:0','-af',f'atempo={factor:.6f}','-f','s16le','-'],input=c,stdout=sp.PIPE,check=True).stdout for c in chunks]
        lengths=[len(c)/(2*SR) for c in chunks]; pcm=bytes(round(pad*SR)*2)+chunks[0]+bytes(round(pause*SR)*2)+chunks[1]; total=dur*SR*2;assert len(pcm)<=total
        w.writeframes(pcm+bytes(total-len(pcm))); seg=[]; local=pad
        for j,words in enumerate(s['speech']):
            parts=re.split(r'(?<=[.!?])\s+',words); weights=[len(z.split())+1 for z in parts]; cur=local
            for z,count in zip(parts,weights):
                end=cur+lengths[j]*count/sum(weights);subtitles.append((start+cur,start+end,z));seg.append((cur,end,z));cur=end
            local+=lengths[j]+pause
        relative.append(seg);start+=dur
(out.with_suffix('.vtt')).write_text('WEBVTT\n\n'+'\n\n'.join(f'{stamp(b)} --> {stamp(e)}\n{z}' for b,e,z in subtitles)+'\n')

def command_lines(key):
    e=events[key];cmd=e['command'].splitlines();return [('cmd',('$ ' if i==0 else '  ')+l) for i,l in enumerate(cmd)]+[('output',l.expandtabs(4)) for l in e['stdout'].splitlines()]

def shot(i,step,cap):
    s=story[i]; typ=s['view']; acc=ochre if typ=='trace' else red if typ in ('edit','bad') else aqua
    im=Image.new('RGB',(W,H),bg);g=ImageDraw.Draw(im)
    def tx(x,y,txt,ft,col=ink):g.text((x,y),txt,font=ft,fill=col,anchor='lt')
    def box(x,y,xx,yy,fill,outline=line):g.rounded_rectangle((x,y,xx,yy),radius=16,fill=fill,outline=outline,width=2)
    tx(62,38,'DEMO01   /   FIELD NOTES',font(22,True,True),aqua);tx(969,40,'PARSELTONGUE  ×  CODEBASE MEMORY',font(22,True),subdued)
    g.line((64,88,1536,88),fill=line,width=2);tx(64,117,s['step'],font(20,True,True),acc);tx(64,158,s['title'],font(50,False,True))
    box(62,244,1166,674,panel); box(1184,244,1536,674,'#1a2932');tx(91,271,s['label'],font(20,True,True),acc);g.line((90,313,1135,313),fill=line,width=2)
    tx(1210,273,'READING GUIDE',font(18,True,True),subdued)
    for j,t in enumerate(s['aside']):
        t=t.replace('→','calls');size=27 if len(t)<22 else 23;tx(1210,346+j*45,t,font(size,False,j%2==1),acc if j%2 else ink)
    if typ=='hook':
        tx(98,351,'Can job B use the slot after job A fails?',font(39,False,True))
        for k,(lab,detail,c) in enumerate([('JOB A','invalid data',ochre),('ONE SLOT','capacity = 1',aqua),('JOB B','valid data',blue)]):
            x=102+k*345;box(x,460,x+273,589,'#0b171e',c);tx(x+19,484,lab,font(27,True,True),c);tx(x+19,538,detail,font(24));
            if k<2:
                left,right=x+283,x+335; g.line((left,524,right,524),fill=subdued,width=3)
                tip=right if k==0 else left; base=tip+(-10 if k==0 else 10)
                g.polygon([(tip,524),(base,517),(base,531)],fill=subdued)
    elif typ=='end':
        for n,(left,right,c) in enumerate([('01   MAP','main calls run_job',ochre),('02   BUILD','Rust inserted cleanup for the lock guard',aqua),('03   RUN','Next job: accepted  /  control: busy',blue)]):
            y=359+91*n;tx(99,y,left,font(24,True,True),c);tx(335,y,right,font(32));
    else:
        rows=command_lines(typ); body_start=339; maxw=1044; ft=font(26,True)
        while max(ft.getlength(t) for col,t in rows if t)>maxw:ft=font(ft.size-1,True)
        # Input and output use distinct colors; output is captured stdout, no invented prompts.
        count=len(events[typ]['command'].splitlines()); h=min(38,(636-body_start)//max(1,len(rows)-1));
        for j,(kind,t) in enumerate(rows[:step]):
            yy=body_start+j*h+(10 if j>=count else 0);col=ink if kind=='cmd' else acc
            tx(95,yy,t,ft,col)
        if typ=='files' and step>=len(rows):
            tx(96,571,'Two Rust files + one project file.',font(28),subdued)
        if typ in ('good','bad') and step>=len(rows):
            tx(96,569,'Worker slot: '+('available' if typ=='good' else 'still held'),font(30,False,True),acc)
        if typ=='edit' and step>=len(rows):tx(96,565,'Control copy only. Original unchanged.',font(28),subdued)
    g.rectangle((0,700,W,H),fill='#0b1219');tx(64,724,'NARRATION',font(15,True,True),subdued);ft=font(33);ln=wrap(cap,ft,1462)
    assert len(ln)<=2,(i,cap,ln)
    for k,t in enumerate(ln):tx(64,757+k*43,t,ft)
    for k in range(10):g.rounded_rectangle((64+k*148,869,202+k*148,874),radius=2,fill=acc if k<=i else line)
    return im

# Only frames that change need rendering; each still has an exact 25-fps duration.
manifest=[]; globals0=0; chapter_meta=[';FFMETADATA1']; contact=Image.new('RGB',(960,270*5));
for i,s in enumerate(story):
    typ=s['view'];dur=s['seconds']; caps=relative[i]; milestones={0,dur*FPS}; cap_starts=[round(b*FPS) for b,_,_ in caps];milestones.update(cap_starts)
    if typ in ('hook','end'):times=[0]
    else:
        in_count=len(events[typ]['command'].splitlines());out_count=len(events[typ]['stdout'].splitlines()); times=[round((.45+.34*k)*FPS) for k in range(in_count)]+[round((.45+.34*in_count+min(1.5,events[typ]['elapsed_s'])+.36*k)*FPS) for k in range(out_count)];milestones.update(times)
    marks=sorted(milestones); written=False
    for n,(lo,hi) in enumerate(zip(marks,marks[1:])):
        if hi<=lo:continue
        ci=max(0,bisect.bisect_right(cap_starts,lo)-1); frame=shot(i,bisect.bisect_right(times,lo),caps[ci][2]); f=d/f'frame_{i}_{n}.png'; frame.save(f,compress_level=3)
        manifest.extend([f"file '{f.name}'",f'duration {(hi-lo)/FPS:.2f}']);
        if not written and lo>=min(6*FPS,marks[-2]):contact.paste(frame.resize((480,270)),((i%2)*480,(i//2)*270));written=True
    chapter_meta.extend(['[CHAPTER]','TIMEBASE=1/1000',f'START={globals0*1000}',f'END={(globals0+dur)*1000}','title='+s['title']]);globals0+=dur
manifest.append(f"file '{f.name}'"); contact.save(d/'contact.jpg');(d/'images.ffconcat').write_text('ffconcat version 1.0\n'+'\n'.join(manifest)+'\n');(d/'chapters.txt').write_text('\n'.join(chapter_meta)+'\n')
if not a.preview:
    ff(['-f','concat','-safe','0','-i',d/'images.ffconcat','-i',d/'narration.wav','-f','ffmetadata','-i',d/'chapters.txt','-map','0:v:0','-map','1:a:0','-map_metadata','2','-map_chapters','2','-t','180','-vf','fps=25','-c:v','libx264','-pix_fmt','yuv420p','-tune','stillimage','-preset','veryfast','-crf','19','-c:a','aac','-b:a','112k','-movflags','+faststart',out])
