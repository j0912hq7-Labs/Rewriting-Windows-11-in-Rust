// RustWindows11 · A closed liquid-metal surface, drawn directly in WebGL 2.
(function startAlloy() {
  const surface = document.querySelector('#alloy');
  const still = matchMedia('(prefers-reduced-motion: reduce)');
  if (!surface || navigator.connection?.saveData) return;
  if (still.matches) {
    still.addEventListener('change',startAlloy,{once:true});
    return;
  }
  const gl = surface.getContext('webgl2', {antialias:true, alpha:true, powerPreference:'low-power'});
  if (!gl) return;
  const vertex = `#version 300 es
  precision highp float;
  layout(location=0) in vec2 uv;
  uniform float time;
  uniform vec4 touch;
  uniform vec4 bead;
  out vec3 pos, normal;
  out float ao;
  mat2 rot(float r) { float s=sin(r), c=cos(r);return mat2(c,s,-s,c); }
  vec3 curve(float u){
    float a=2.*u, f=3.*u+.19*sin(time*.7);
    float r=2.14+1.10*cos(f)+.33*sin(2.*u+.4*time)+.13*cos(u-time*.48);
    vec3 p=vec3(r*cos(a),r*sin(a),1.2*sin(f));
    p.yz=rot(.46+.13*sin(time*.43)+touch.y*.04)*p.yz;
    p.xz=rot(-.34+.13*cos(time*.51)+touch.x*.04)*p.xz;
    p.xy=rot(-.85+.13*sin(time*.32))*p.xy;
    return p;
  }
  vec3 body(float u,float v){
    vec3 c=curve(u), t=normalize(curve(u+.002)-curve(u-.002));
    vec3 n=normalize(cross(t,vec3(0.,0.,1.))), b=cross(t,n);
    float spin=2.*u+.5*sin(5.*u+time*.56)-.33*time;
    float a=v+spin;
    float s=.73+.33*sin(3.*u-time*.56+.8)+.17*sin(2.*u+time*.39)+.078*cos(7.*u+time*.37);
    s+=.057*cos(3.*a+sin(4.*u+time*.53))+.042*sin(5.*a+2.*u);
    s+=.017*sin(7.*a-3.*u+.5*time)+.075*sin(2.*v+4.*u+time*.34);
    s=max(.105,s);
    float fold=pow(.5+.5*cos(6.*a+1.2*sin(u*3.+time*.6)),4.);
    s*=1.+.064*fold+.022*sin(10.*a+sin(7.*u));
    float compression=.68+.16*sin(u*3.+time*.7);
    vec3 p=c+s*(cos(a)*(cos(spin)*n-sin(spin)*b)
               +compression*sin(a)*(sin(spin)*n+cos(spin)*b));
    if(bead.w<0.){
      float k=bead.x,delta=.65*k+.18*sin(u*5.+k*12.);
      float d=.91+.34*sin(2.*u+time*.44+k*5.)+.17*cos(5.*u-k);
      float angle=3.*u+k*2.16+delta+time*.24;
      float thin=.022+.122*pow(.5+.5*cos(6.*u+k+time*.55),3.);
      p=c+(cos(angle)*n+sin(angle)*b)*d+thin*(cos(v)*n+sin(v)*b);
    }
    vec2 d=p.xy-touch.xy;
    float r=length(d), weight=exp(-1.05*r*r)*touch.z;
    p+=weight*vec3(.34*d,.68*cos(3.1*r-touch.w));
    return p;
  }
  void main(){
    float u=uv.x,v=uv.y;
    if(bead.w<=0.){
      pos=body(u,v);
      vec3 du=body(u+.001,v)-body(u-.001,v);
      vec3 dv=body(u,v+.001)-body(u,v-.001);
      normal=normalize(cross(dv,du));
      ao=clamp(.65+.25*pos.z+.115*length(pos.xy)-.16, .28,1.);
    }else{
      normal=vec3(cos(u)*sin(v),sin(u)*sin(v),cos(v));
      float wave=time*.68+bead.x+bead.y;
      vec3 s=vec3(1.+.09*sin(wave),1.-.09*sin(wave),1.);
      pos=bead.xyz+vec3(.09*cos(wave),.16*sin(wave),.01)+normal*s*bead.w;
      normal/=s; ao=.97;
    }
    gl_Position=vec4(pos.xy/5.12,-pos.z/8.,1.);
  }`;
  const fragment = `#version 300 es
  precision highp float;
  in vec3 pos, normal;
  in float ao;
  out vec4 pixel;
  float shine(float d,float width){float x=d/width;return exp(-x*x);}
  float strip(float x,float a,float b,float edge){return smoothstep(a-edge,a+edge,x)*(1.-smoothstep(b-edge,b+edge,x));}
  vec3 room(vec3 r){
    float u=r.x, v=r.y+.27*r.x-.16*r.z, z=r.z;
    vec3 steel=vec3(.76,.84,.98), white=vec3(.98,1.,1.), lilac=vec3(.56,.56,.71);
    vec3 a=vec3(.008,.011,.017);
    a+=steel*(.15*shine(v-.9,.36)+.135*shine(v+.68,.27));
    a+=white*(1.05*strip(v,.51,.70,.052)*smoothstep(-.74,.25,z)+.27*shine(v-.79,.19));
    a+=steel*(.4*strip(v,-.57,-.34,.045)*(1.-smoothstep(-.45,.6,z)));
    a+=white*(.91*shine(v+.32,.024)+.17*shine(v+.27,.065))*smoothstep(-.4,.6,-z);
    a+=lilac*.23*shine(v+.87,.16);
    float panel=u-.2*r.y;
    a+=white*(.85*strip(panel,-.77,-.60,.037)+.17*shine(panel+.7,.23))*smoothstep(-.15,.52,z);
    a+=vec3(1.,.92,.82)*(.94*strip(panel,.51,.57,.023)+.16*shine(panel-.73,.22))*smoothstep(.24,.83,z);
    a+=vec3(.85,.94,1.)*(1.12*strip(z,-.475,-.39,.023)+.2*shine(z+.48,.15))*smoothstep(-.5,.3,-u);
    a+=steel*.62*shine(z-.0,.11)*smoothstep(.44,.9,u);
    a+=white*.91*shine(z-.04,.017)*smoothstep(.55,.93,u);
    a+=vec3(.49,.64,.99)*.2*shine(v+.035,.055)*smoothstep(.31,.93,z);
    a+=white*.58*shine(v-.11,.013)*smoothstep(.88,.99,z);
    return a;
  }
  void main(){
    vec3 n=normalize(normal), view=normalize(vec3(-pos.xy*.041,1.));
    if(n.z<0.)n=-n;
    vec3 r=reflect(-view,n);
    float edge=pow(1.-abs(dot(n,view)),3.);
    vec3 color=room(r)*ao;
    color=pow(max(color,vec3(0.)),vec3(1.27))*.97;
    color+=vec3(.78,.85,1.)*edge*.48;
    color+=vec3(.034,.045,.067)*pow(1.-abs(n.z),1.8);
    color+=.009*(fract(52.982*fract(dot(gl_FragCoord.xy,vec2(.06711,.005837))))-.5);
    pixel=vec4(color,1.);
  }`;
  const program=gl.createProgram();
  for (const [type, src] of [[gl.VERTEX_SHADER,vertex],[gl.FRAGMENT_SHADER,fragment]]) {
    const shader=gl.createShader(type);
    gl.shaderSource(shader,src);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader,gl.COMPILE_STATUS)) {console.warn(gl.getShaderInfoLog(shader));return;}
    gl.attachShader(program,shader);
    gl.deleteShader(shader);
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program,gl.LINK_STATUS)) return;
  gl.useProgram(program);
  gl.enable(gl.DEPTH_TEST);
  const uniform=k=>gl.getUniformLocation(program,k);
  const time=uniform('time'),touch=uniform('touch'),bead=uniform('bead');
  function mesh(m,n,half){
    const vao=gl.createVertexArray(),points=[],index=[];
    gl.bindVertexArray(vao);
    for(let i=0;i<=m;i++)for(let j=0;j<=n;j++){
      points.push(i*2*Math.PI/m,j*(half?1:2)*Math.PI/n);
      const k=i*(n+1)+j;
      if(i<m&&j<n)index.push(k,k+1,k+n+1,k+1,k+n+2,k+n+1);
    }
    gl.bindBuffer(gl.ARRAY_BUFFER,gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER,new Float32Array(points),gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0,2,gl.FLOAT,false,0,0);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER,gl.createBuffer());
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER,new Uint32Array(index),gl.STATIC_DRAW);
    return ()=>{gl.bindVertexArray(vao);gl.drawElements(gl.TRIANGLES,index.length,gl.UNSIGNED_INT,0);};
  }
  const compact=surface.clientWidth<510;
  const drawBody=compact?mesh(280,80,false):mesh(416,120,false),drawThread=mesh(384,20,false),drawBead=mesh(40,22,true);
  const beads=[[-3.61,2.31,.2,.13],[-3.15,2.76,-1,.064],[2.79,2.95,.5,.12],[3.58,2.11,.3,.15],[4.04,1.64,.2,.047],[-3.68,-2.64,.3,.11],[-2.97,-3.23,-.1,.18],[-1.83,-3.62,.3,.058],[3.98,-1.86,.2,.078]];
  let x=0,y=0,tx=0,ty=0,pressure=0,impulse=0,t=0,previous=0,frame=0,visible=false,paused=false;
  function interact(e){
    const rect=surface.getBoundingClientRect();
    const a=((e.clientX-rect.left)/rect.width-.5)*10.24,b=(.5-(e.clientY-rect.top)/rect.height)*10.24;
    impulse=Math.min(1.3,impulse+.18+Math.hypot(a-tx,b-ty)*.45);
    tx=a;ty=b;
  }
  surface.addEventListener('pointermove',interact);
  surface.addEventListener('pointerdown',interact);
  surface.addEventListener('pointerleave',()=>{tx=ty=impulse=0;});
  function resize(){
    const side=Math.min(1580,Math.round(surface.clientWidth*Math.min(devicePixelRatio,2)));
    surface.width=surface.height=side;
    gl.viewport(0,0,side,side);
  }
  function draw(now){
    frame=0;
    if(!visible||paused||document.hidden||still.matches||gl.isContextLost())return;
    frame=requestAnimationFrame(draw);
    if(now-previous<31)return;
    const dt=Math.min(.065,(now-previous)*.001);
    previous=now;t+=dt*.65;
    x+=(tx-x)*.18; y+=(ty-y)*.18;
    pressure+=(impulse-pressure)*.22;impulse*=.88;
    gl.clear(gl.COLOR_BUFFER_BIT|gl.DEPTH_BUFFER_BIT);
    gl.uniform1f(time,t);
    gl.uniform4f(touch,x,y,pressure,pressure*2.);
    gl.uniform4f(bead,0,0,0,0);drawBody();
    for(let i=1;i<=3;++i){gl.uniform4f(bead,i,0,0,-1);drawThread();}
    for(const b of beads){gl.uniform4fv(bead,b);drawBead();}
    if(!surface.classList.contains('live')) {
      surface.classList.add('live');
      surface.parentElement.classList.add('ready');
    }
  }
  function wake(){if(!frame) frame=requestAnimationFrame(draw);}
  resize();
  new ResizeObserver(()=>{if(!paused && visible){resize();previous=0;wake();}}).observe(surface);
  new IntersectionObserver(([e])=>{visible=e.isIntersecting;if(visible && !paused){ resize(); previous=0; wake(); }}).observe(surface);
  document.addEventListener('visibilitychange',wake);
  document.addEventListener('metal-pause',e=>{
    paused=e.detail;
    if(!paused && visible){resize();previous=0;}
    wake();
  });
  still.addEventListener('change',wake);
  surface.addEventListener('webglcontextlost',()=>{
    surface.classList.remove('live');
    surface.parentElement.classList.remove('ready');
  });
})();
