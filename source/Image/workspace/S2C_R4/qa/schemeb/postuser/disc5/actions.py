"""Human input boundaries for the local, operator-reviewed ISO trial."""
import re,time
from layout import need,pin,now
ALIASES={'win':'meta_l','space':'spc','enter':'ret','escape':'esc','pgdown':'pgdn','del':'delete'}
MODIFIERS={'ctrl','alt','shift','meta_l','meta_r'}
CODES=set('abcdefghijklmnopqrstuvwxyz0123456789')|MODIFIERS|{'ret','tab','esc','backspace','spc','pgup','pgdn','end','home',
    'left','up','right','down','insert','delete','semicolon','equal','comma','minus','dot','slash','grave_accent',
    'bracket_left','backslash','bracket_right','apostrophe','caps_lock'}|{f'f{i}'for i in range(1,13)}
GENERAL={'key','keys','click','move','wheel'}
READ={'shot','status','checkpoint'}
def args(op,values):
    count={'shot':1,'status':0,'step':1,'boot':1,'watch':1,'mark':1,'next':3,'desktop':1,'key':1,'move':2,
           'click':3,'wheel':1,'power':0,'quit':1,'checkpoint':1}
    need((op=='keys'and 1<=len(values)<=40)or count.get(op)==len(values),'unknown command or parameter count')
    need(all(type(x)is str and 1<=len(x)<=80 and x.isascii()for x in values),'ASCII command arguments')
    if op in ('boot','watch','mark','next','desktop','quit'):pin(values[0])
    if op in ('checkpoint','shot'):need(re.fullmatch('[a-zA-Z0-9_-]{1,48}',values[0]),'frame label')
    if op=='step':need(values[0].isdigit()and 100<=int(values[0])<=3000,'step duration 100..3000 ms')
    if op in ('key','keys'):
        for v in values:chord(v)
    if op in ('move','click','next'):
        start=int(op!='move')
        need(all(v.isdigit()and len(v)<=4 for v in values[start:]),'unsigned coordinates')
        if op=='click':need(values[0]in ('left','right','middle','double'),'mouse button')
    if op=='wheel':need(values[0]in ('up','down'),'wheel direction')
def chord(text):
    c=[ALIASES.get(k,k)for k in text.lower().split('+')]
    need(1<=len(c)<=5 and len(set(c))==len(c) and set(c)<=CODES and set(c[:-1])<=MODIFIERS,'one QEMU key chord')
    return c
def key(k,down):return dict(type='key',data=dict(down=down,key=dict(type='qcode',data=k)))
def button(which,down):return dict(type='btn',data=dict(down=down,button=which))
def point(x,y,w,h):
    need(0<=x<w and 0<=y<h and w>1 and h>1,'outside current display')
    return [dict(type='abs',data=dict(axis=name,value=round(coord*32767/(length-1)))) for name,coord,length in (('x',x,w),('y',y,h))]
def allowed(mode,phase,op):
    need(mode in ('uefi','bios'),'firmware')
    if op in READ or op=='quit':return
    if phase=='holding':need(op in ('step','boot','watch'),'not past boot prompt')
    elif phase=='observing':need(op=='mark'or(mode=='uefi'and op=='next'),'only manually reviewed empty disk')
    elif phase=='marked':need(mode=='uefi'and op=='next','BIOS stops at disk selection')
    elif phase=='installing':need(mode=='uefi'and op=='desktop','first-login screenshot required')
    elif phase=='desktop':need(mode=='uefi'and op in GENERAL|{'power'},'desktop-only action')
    else:raise ValueError('finalizing')
class Controller:
    def __init__(self,link,log,ev,mode,sleep=time.sleep):
        self.link=link;self.log=log;self.ev=ev;self.mode=mode;self.sleep=sleep
        self.phase='holding';self.frames=0;self.attempts=0;self.latest=None;self.review={};self.steps=0
        self.inputs=0;self.marks={};self.quitting=False;self.initial=time.monotonic()
    def shot(self,name):
        self.attempts+=1
        frame=self.link.capture(self.ev/'frames'/f'{self.attempts:06d}-{name}.png')
        self.frames+=1
        frame.update(label=name,index=self.frames,utc=now(),phase=self.phase,resets=self.link.resets)
        self.log.add('frame',**frame)
        self.latest=frame
        self.review[frame['sha256']]=(self.phase,frame)
        return frame
    def info(self):
        return dict(phase=self.phase,mode=self.mode,latest=self.latest,frames=self.frames,resets=self.link.resets,
                    inputBatches=self.inputs,marks=self.marks,chain=self.log.head,activeSeconds=round(time.monotonic()-self.initial,3))
    def acknowledge(self,reference,label,exact=True):
        need(pin(reference)in self.review,'unknown frame')
        state,old=self.review[reference]
        need(state==self.phase or label=='quit','stale phase screenshot')
        current=self.shot('check-'+label)
        need((old['width'],old['height'])==(current['width'],current['height']),'resolution changed, refresh')
        if exact:need(current['sha256']==reference,'screen changed, inspect fresh capture before retry')
        self.log.add('human-review',operation=label,prior=old,current=current)
        return current
    def send(self,events):
        need(1<=len(events)<=8 and self.phase in ('prompt-key','next-click','desktop'),'input gate')
        self.inputs+=1
        self.log.add('input-intent',phase=self.phase,events=events,number=self.inputs)
        self.link.call('input-send-event',events=events)
        self.log.add('input-sent',number=self.inputs)
    def keys(self,c):
        down=[key(k,True)for k in c];up=[key(k,False)for k in reversed(c)]
        try:self.send(down);self.sleep(.075)
        finally:self.send(up)
    def click(self,button_name,x,y,shot):
        self.send(point(x,y,shot['width'],shot['height']))
        self.sleep(.11)
        for i in range(2 if button_name=='double'else 1):
            name='left'if button_name=='double'else button_name
            if i:self.sleep(.09)
            try:self.send([button(name,True)]);self.sleep(.08)
            finally:self.send([button(name,False)])
    def wait_status(self,status):
        for _ in range(40):
            if self.link.call('query-status')['status']==status:return
            self.sleep(.05)
        raise RuntimeError('QMP status transition failed')
    def step(self,ms):
        need(self.phase=='holding'and 100<=ms<=3000,'firmware step only')
        self.log.add('timed-step',ms=ms)
        self.link.call('cont')
        self.sleep(ms/1000)
        self.link.call('stop')
        self.wait_status('paused')
        self.steps+=1
        self.shot('firmware')
    def act(self,op,values):
        args(op,values);allowed(self.mode,self.phase,op)
        if op=='status':return self.info()
        if op=='shot':self.shot(values[0]);return self.info()
        if op=='checkpoint':
            self.log.add('checkpoint',label=values[0]);return self.info()
        self.link.attest('paused' if self.phase=='holding'else None)
        if op=='step':self.step(int(values[0]))
        elif op in ('watch','boot'):
            snap=self.acknowledge(values[0],op)
            need(self.inputs==0 and not {'boot','watch'}.intersection(self.marks),'only one initial boot action')
            self.marks[op]=snap
            self.link.call('cont');self.wait_status('running')
            if op=='boot':
                self.phase='prompt-key'
                try:self.keys(['spc'])
                finally:self.phase='observing'
            else:self.phase='observing'
            self.initial=time.monotonic()
            self.shot('observe')
        elif op=='mark':
            snap=self.acknowledge(values[0],'empty')
            self.marks['empty']=snap
            self.phase='marked';self.shot('marked')
        elif op=='next':
            x,y=map(int,values[1:])
            snap=self.acknowledge(values[0],'next')
            point(x,y,snap['width'],snap['height'])
            self.marks['empty']=snap;self.marks['nextXY']=[x,y]
            self.marks['resetCountAtNext']=self.link.resets
            self.phase='next-click'
            try:self.click('left',x,y,snap)
            finally:self.phase='installing'
            self.initial=time.monotonic()
            self.shot('after-next')
        elif op=='desktop':
            need(self.frames>self.marks['empty']['index'] and self.link.resets>self.marks['resetCountAtNext'],'natural restart not yet observed')
            self.marks['desktop']=self.acknowledge(values[0],'desktop',exact=False)
            self.phase='desktop';self.shot('review')
        elif op in GENERAL:
            if op in ('key','keys'):
                for s in values:self.keys(chord(s));self.sleep(.045)
            elif op=='wheel':
                name='wheel-'+values[0]
                self.send([button(name,True),button(name,False)])
            else:
                f=self.shot('before-mouse')
                x,y=map(int,values[-2:])
                if op=='move':self.send(point(x,y,f['width'],f['height']))
                else:self.click(values[0],x,y,f)
            self.sleep(.25);self.shot('after-input')
        elif op=='power':
            self.log.add('acpi-request')
            self.link.call('system_powerdown')
        elif op=='quit':
            self.acknowledge(values[0],'quit',exact=False)
            self.log.add('operator-quit',phase=self.phase)
            self.quitting=True
            try:self.link.call('quit')
            except (EOFError,ConnectionError):pass
        else:raise ValueError('operation')
        return self.info()

