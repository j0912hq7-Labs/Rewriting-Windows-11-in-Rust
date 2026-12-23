/* metal.js: one pool of liquid metal in screen space. WebGL2, no libraries, the same file in both sites.
   Pass 1 (half size): every drop, bridge, letter and frame is a distance with a surface normal; they are joined smoothly, the way mercury joins.
   Pass 2 (full size): edges, reflections from a lit studio (matcap), films behind, the floor, and drops that bend what is behind them.
   Units are CSS pixels, y down. Same input, same picture: nothing in here keeps state. */
(() => {
'use strict';
const ND = 40, NL = 30, NR = 4;
const VS = `#version 300 es
void main(){vec2 p=vec2((gl_VertexID<<1)&2,gl_VertexID&2);gl_Position=vec4(p*2.-1.,0,1);}`;
const DEC = `#version 300 es
precision highp float;precision highp sampler2D;uniform sampler2D t;uniform vec2 rg;out vec4 o;
vec3 at(ivec2 p,int k){ivec2 s=textureSize(t,0);p=clamp(p,ivec2(0),ivec2(s.x-1,s.y/2-1));return texelFetch(t,p+ivec2(0,k*s.y/2),0).rgb*255.;}
void main(){ivec2 p=ivec2(gl_FragCoord.xy);vec3 a=at(p,0),b=at(p,1);float nx=0.,ny=0.,w=0.;
for(int j=-1;j<=1;j++)for(int i=-1;i<=1;i++){float k=(i==0?2.:1.)*(j==0?2.:1.);nx+=k*at(p+ivec2(i,j),0).b;ny+=k*at(p+ivec2(i,j),1).b;w+=k;}
o=vec4((a.r*256.+a.g)/65535.*2.*rg.x-rg.x,(nx/w-128.)/127.,(ny/w-128.)/127.,(b.r*256.+b.g)/65535.*rg.y);}`;
const FIELD = `#version 300 es
precision highp float;precision highp sampler2D;
float ss(float a,float b,float x){float t=clamp((x-a)/(b-a),0.,1.);return t*t*(3.-2.*t);}vec2 ss(vec2 a,vec2 b,vec2 x){vec2 t=clamp((x-a)/(b-a),0.,1.);return t*t*(3.-2.*t);}
uniform vec2 V;uniform float q,K;uniform int nd,nl;uniform vec4 D[${ND}];uniform vec2 Ds[${ND}];uniform vec4 La[${NL}],Lb[${NL}];
uniform sampler2D shp;uniform vec4 G,Gb;uniform vec4 Gm;uniform float Gg,Gg2;
uniform int nr;uniform vec4 Ra[${NR}],Rb[${NR}],Rc[${NR}];
out vec4 o;
float d;vec2 n;float c;
void add(float e,vec2 m,float g,float k){k=max(k,.01);float h=max(k-abs(d-e),0.)/k,w=e<d?1.-.5*h:.5*h;d=min(d,e)-h*h*k*.25;n=mix(n,m,w);c=mix(c,g,w);}
float cutmax(float a,float b,float k,out float w){float h=max(k-abs(a-b),0.)/k;w=b>a?1.-.5*h:.5*h;return max(a,b)+h*h*k*.25;}
void main(){vec2 p=vec2(gl_FragCoord.x,V.y*q-gl_FragCoord.y)/q;d=1e4;n=vec2(0);c=0.;
 if(G.z>0.){                                                  // letters: Gb is their box in film pixels, Gm = growth front, melt, thinning, time
  float s=G.z/2560.;vec2 f=(p-G.xy)/s;float melt=Gm.y;
  float w1=sin(f.x*.0123+1.7)*.5+.5,w2=sin(f.x*.0291+4.1)*.5+.5,a=melt*(.10+.34*w1*w2);
  f.y-=Gg2*Gg2*70.;f.y=Gb.y+(f.y-Gb.y)/(1.+a);f.x+=melt*7.*sin(f.y*.021+f.x*.006);
  vec2 u=clamp(f,Gb.xy+2.,Gb.zw-2.);float away=length(f-u);vec2 sz=Gb.zw-Gb.xy;vec4 t=texture(shp,(u-Gb.xy)/sz);
  float yy=(f.y-Gb.y)/sz.y,bd=sin(t.w*.031+1.1);float cutn=Gm.z*(.25+.75*ss(0.,420.,t.w))-2.*melt*bd,e=t.x+away+cutn,bul=(5.+Gm.z*.5)*exp(-(t.w-Gm.x+26.)*(t.w-Gm.x+26.)/900.)*step(Gm.x,1500.);vec2 m=t.yz*(1.+max(t.x,0.)/31.)/max(1.-(cutn-bul)/31.,.2);m*=min(1.,1./max(length(m),1e-3));if(away>0.)m=normalize(f-u);
  vec2 ex=vec2(4.,0.)/sz;vec2 uv=(u-Gb.xy)/sz;vec2 gt=vec2(texture(shp,uv+ex.xy).w-texture(shp,uv-ex.xy).w,texture(shp,uv+vec2(0.,4./sz.y)).w-texture(shp,uv-vec2(0.,4./sz.y)).w);
  float fr=t.w-Gm.x;e-=bul;float w;vec2 fn=gt/(length(gt)+1e-4)*clamp(1.+fr/34.,0.,1.);
  if(Gm.x<1500.){e=cutmax(e,fr,30.,w);m=mix(m,fn,w);}
  add(e*s,m,-max(Gg,.3),.01);}
 for(int j=0;j<nr;j++){vec4 R=Ra[j],Rm=Rb[j];float Rg=Rc[j].x;vec2 Rt=Rc[j].yz;                                                // the frame: a round bar bent into a rounded rectangle, growing from the middle of its lower side
  vec2 x=p-R.xy;float cr=Rm.x,tb=Rm.y;vec2 a=abs(x),b=R.zw-cr,k=a-b;
  float e=length(max(k,0.))+min(max(k.x,k.y),0.)-cr;vec2 g=(k.x>0.&&k.y>0.)?k/max(length(k),1e-3):(k.x>k.y?vec2(1,0):vec2(0,1));g*=sign(x);
  float arc=cr*1.5708,s;if(k.x>0.&&k.y>0.){float t=atan(k.y,k.x);s=x.y>0.?b.x+cr*(1.5708-t):b.x+arc+2.*b.y+cr*t;}
  else if(k.x>k.y)s=b.x+arc+b.y-x.y;else s=x.y>0.?a.x:b.x*2.+2.*arc+2.*b.y-a.x;
  float fr=s-Rm.z-sign(x.x)*Rm.w*ss(0.,120.,s),wob=(1.+.75*Rt.y*exp(-(fr+tb*2.6)*(fr+tb*2.6)/(tb*tb*7.)))*(1.-.34*Rt.y*ss(tb*26.,tb*4.,-fr))*(1.+.13*x.y/R.w),hl=2.*(b.x+b.y+arc),en=ss(0.,60.,s)*ss(0.,60.,hl-s),pa=s*.0173+1.+sign(x.x)*.9,pb=s*.041+Rt.x*.35;vec2 ga=abs(g),along=vec2(sign(x.x)*(x.y>0.?ga.y:-ga.y),-ga.x);wob*=1.+en*(.06*sin(pa)+.035*sin(pb));float tw=tb*wob,cp=Rm.z<hl+tb*3.?max(fr+tw,0.):0.,q0=max(length(vec2(e,cp)),1e-3),dd=q0-tw;vec2 m=(g*e+along*cp)/q0*clamp(1.+dd/tw,0.,1.)-along*en*(1.-min(cp,1.))*(.11*cos(pa)+.10*cos(pb));
  add(dd,m,-max(Rg,.3),min(K,tb*2.));}
 for(int i=0;i<nl;i++){vec4 A=La[i],B=Lb[i];vec2 pa=p-A.xy,ba=A.zw-A.xy;float bl=max(length(ba),1e-3),h=clamp(dot(pa,ba)/(bl*bl),0.,1.),g=1.-h,mid=B.y-.5*(B.x+B.z),r=mix(B.x,B.z,h*h*(3.-2.*h))+mid*16.*g*g*h*h;float rb=max(B.z,.01);vec2 vb=p-A.zw;float lb=length(vb),eb=lb-rb;if(r<.15&&(rb<.3||eb>30.))continue;float sl=clamp((6.*g*h*(B.z-B.x)+mid*32.*g*h*(g-h))/bl,-3.,3.);vec2 v=pa-ba*h;float l=length(v);sl*=ss(0.,1.,bl/(max(B.x,B.z)*1.2+1.))*exp(-max(l-r,0.)/(r+6.));float ee=r<.15?1e3:(l-r)/sqrt(1.+sl*sl*.5);vec2 nn=(v/max(l,1e-3)*clamp(l/max(r,.15),0.,1.)-ba/bl*sl)/sqrt(1.+sl*sl),nb=vb/max(lb,1e-3)*clamp(lb/rb,0.,1.);float kk=rb*.45+.01,hh=max(kk-abs(ee-eb),0.)/kk,ww=eb<ee?1.-.5*hh:.5*hh;ee=min(ee,eb)-hh*hh*kk*.12;nn=mix(nn,nb,ww);add(ee,nn,B.w,min(K,max(r,rb*.6)*1.5)*(B.w<-.305?.15:1.));if(B.w>0.){float w=clamp(.5-(l-r)*.5,0.,1.)*ss(0.,.5,B.w);d=mix(d,l-r,w);n=mix(n,v/max(l,1e-3)*clamp(l/r,0.,1.),w);c=mix(c,B.w,w);}}
 for(int i=0;i<nd;i++){vec4 A=D[i];if(A.z<.2)continue;vec2 e=Ds[i],v=(p-A.xy)/e;float l=length(v),z=clamp(1.-l*l/(A.z*A.z),0.,1.);vec2 g=v/e;float gl=length(g);add((l-A.z)*l/max(gl,1e-3),g/sqrt(gl*gl+z*A.z*A.z),A.w,min(K,A.z*1.1));}
 o=vec4(d,n,c);}`;
const SHOW = `#version 300 es
precision highp float;precision highp sampler2D;
float ss(float a,float b,float x){float t=clamp((x-a)/(b-a),0.,1.);return t*t*(3.-2.*t);}vec2 ss(vec2 a,vec2 b,vec2 x){vec2 t=clamp((x-a)/(b-a),0.,1.);return t*t*(3.-2.*t);}
uniform vec2 V;uniform float q,T;uniform sampler2D fld,mat,f0,f1,mdr;uniform vec4 S0,S1,C0,C1;uniform vec2 A;uniform vec4 clip;uniform vec4 pol;
uniform vec3 flo;uniform vec4 rip[8];uniform float lens,heat,glow;uniform vec4 mir;uniform vec3 hot;
out vec4 o;
vec4 F(vec2 p){return texture(fld,vec2(p.x/V.x,1.-p.y/V.y));}
vec3 film(sampler2D t,vec4 r,vec2 p,bool soft){vec2 u=(p-r.xy)/r.zw;vec2 e=soft?ss(vec2(0.),vec2(.06,.05),u)*ss(vec2(0.),vec2(.06,.05),1.-u):step(vec2(0.),u)*step(u,vec2(1.));return texture(t,clamp(u,0.,1.)).rgb*e.x*e.y;}
float box(vec2 p,vec4 C,float r){vec2 k=abs(p-C.xy-C.zw*.5)-C.zw*.5+r;return length(max(k,0.))+min(max(k.x,k.y),0.)-r;}
vec3 cut(sampler2D t,vec3 c,vec4 S,vec4 C,float r,float a,vec2 p){float e=clamp(.5-box(p,C,r)*q,0.,1.);if(e<=0.)return c;vec2 u=(p-C.xy)/C.zw;float open=ss(0.,.35,a*1.5-distance(u,vec2(.5,1.))*.75);return mix(c,film(t,S,p,false),e*open);}
vec3 scene(vec2 p){vec3 c=vec3(0);if(A.x>0.){if(clip.y>.5){float w=p.y-flo.x;c+=film(f0,S0,p,true)*A.x*(flo.y<=0.?1.:w>0.?.6*exp(-w/flo.z):1.-.4*ss(-8.,0.,w));}else c=cut(f0,c,S0,C0,clip.x,A.x,p);}
 if(A.y>0.){if(clip.w>.5)c+=film(f1,S1,p,true)*A.y;else c=cut(f1,c,S1,C1,clip.z,A.y,p);}return c;}
/* a still pool under a long soft light. Seen from low down: far away it is a mirror of the light, close by it is dark. Rings travel on it. */
vec3 lake(vec2 p,out vec2 off){float t=(p.y-pol.x)/(V.y*.62),z=1./(max(t,0.)+.085),x=(p.x-V.x*.5)/V.y*z;vec2 n=vec2(.010*sin(x*1.7+T*.31)+.006*sin(x*3.1-z*1.3-T*.23),.012*sin(z*1.9-T*.35+x*.6)+.006*sin(z*3.7+T*.27));float far=ss(11.8,6.,z);n*=far;
 for(int i=0;i<8;i++){if(rip[i].w<=0.)continue;float ti=(rip[i].y-pol.x)/(V.y*.62),zi=1./(max(ti,0.)+.085),xi=(rip[i].x-V.x*.5)/V.y*zi;vec2 e=vec2(x-xi,(z-zi)*.8);float l=length(e),a=rip[i].z,g=a*1.25,w=cos((l-g)*13.)*exp(-abs(l-g)*3.2)*exp(-a*1.15)*rip[i].w*ss(0.,.12,a)*far;n+=e/max(l,.02)*w*.20;}
 off=vec2(n.x*300.,n.y*160.)*(.25+t);float el=.055+.62*t+n.y*1.7,az=(p.x/V.x-.5)*1.15+n.x*2.6;
 float s1=ss(.085,.13,el)*ss(.46,.15,el)*(.35+.65*ss(.30,.12,el))*ss(.66,.10,abs(az+.05)),s2=ss(.055,.02,abs(abs(az)-.66))*ss(.02,.2,el)*ss(.75,.45,el),s3=ss(.46,.50,el)*ss(.60,.55,el)*ss(.34,.10,abs(az-.12)),w=exp(-pow((az-.36)/.10,2.)-pow((el-.445)/.022,2.));
 vec3 c=vec3(.014,.016,.020)+vec3(.80,.86,.95)*(s1*.62+s2*.30+s3*.10)+vec3(1.,.44,.16)*w*.55+vec3(.5,.56,.66)*exp(-max(el,0.)*26.)*.42;return c*(.30+.70*exp(-t*1.35));}
vec3 metal(vec2 n,vec2 p,float rnd){float l=length(n);if(l>.999)n*=.999/l;l=min(l,.999);
 vec2 m=n+vec2(.26,.20)*(p/V-.5)*(1.-l*l)+.030*(1.-l*l)*vec2(sin(p.y*.027+p.x*.008+T*.5),cos(p.x*.023-p.y*.011-T*.4));
 m*=min(1.,.985/max(length(m),1e-3));vec3 c=mix(texture(mat,.5+m*.485).rgb,texture(mdr,.5+m*.485).rgb,rnd);if(mir.x>0.){bool own=mir.w<3.;vec2 u=own?(p-S1.xy)/S1.zw:.5+mir.yz*n*(1.+.25*l*l);vec3 s=textureLod(f1,clamp(u,.04,.96),mir.w).rgb;float w=mir.x*(own?ss(1.02,.965,length((u-vec2(.5,.5045))/mir.yz)):ss(.96,.35,l));c=mix(c,own?s/1.12+c*c*.30*(1.-mir.x):s*1.25+c*c*.55,w);}float rim=pow(l,7.);float dn=ss(.05,.95,m.y);c*=1.-.34*dn;c+=vec3(.55,.60,.68)*rim*.35*(1.-.8*dn);return c*1.12;}
vec4 look(vec2 p,float px){vec4 f=F(p);float a=clamp(.5-f.x*px,0.,1.)*ss(-1.,-.45,f.w);vec3 c=vec3(0);if(a>0.){c=metal(f.yz,p,ss(-.28,-.03,f.w));
  if(f.w>.02){float k=ss(.05,.95,f.w),l=dot(f.yz,f.yz);vec2 b=f.yz*lens*(.42+.30*l);vec3 s=vec3(scene(p-b*.965).r,scene(p-b).g,scene(p-b*1.035).b)*1.06;float e=ss(.55,1.,l);c=mix(c,s*(1.-.55*e)+c*(.035+.80*e),k);}}
 return vec4(c,a);}
void main(){vec2 p=vec2(gl_FragCoord.x,V.y*q-gl_FragCoord.y)/q;vec3 c=scene(p);
 vec4 f=F(p);float gl=max(exp(-max(f.x,0.)/glow)-.05,0.)*.10*ss(-1.,-.2,f.w);c+=vec3(.80,.87,1.)*gl*(1.-A.y*step(box(p,C1,clip.z),0.)*(1.-clip.w))*(1.-A.x*step(box(p,C0,clip.x),0.)*(1.-clip.y));
 vec2 po=vec2(0);if(pol.w>0.&&p.y>pol.x-2.){vec3 l=lake(p,po);float t=(p.y-pol.x)/(V.y*.62),z=1./(max(t,0.)+.085),d=length(vec2((p.x-pol.y)/V.y*z,(z-3.2)*.5)),in_=ss(pol.z,pol.z*.93-.02,d)*ss(-1.,1.,p.y-pol.x);l+=vec3(.8,.87,1.)*exp(-abs(d-pol.z*.96)*26.)*.5*ss(9.,3.,pol.z);c=mix(c,l,in_*pol.w);}
 if(flo.y>0.&&p.y>flo.x-30.){float dep=p.y-flo.x,wv=0.;vec2 off=vec2(0);
  for(int i=0;i<8;i++){if(rip[i].w<=0.||pol.w>0.)continue;vec2 e=(p-vec2(rip[i].x,flo.x))*vec2(1.,3.4);float l=length(e),g=rip[i].z*260.,w=sin((l-g)*.11)*exp(-abs(l-g)*.026)*exp(-rip[i].z*2.3)*rip[i].w*ss(0.,.10,rip[i].z);wv+=w;off+=e/max(l,1.)*w*9.;}
  off+=po;if(dep>0.){vec2 r=vec2(p.x+off.x+(1.2+dep*.035)*sin(dep*.075+T*.9)+dep*.03*sin(p.x*.011-T*.6),flo.x-dep*1.04-off.y);
   float b=.30+dep*.020;vec4 a=vec4(0);for(int i=-1;i<=1;i++){vec4 s=look(r+vec2(float(i)*dep*.02,float(i)*b*2.),1./(1.+b*1.2));vec2 z=r+vec2(float(i)*dep*.02,float(i)*b*2.);if(A.y>0.&&clip.w<.5&&s.a<1.){float w=clamp(.5-box(z,C1,clip.z),0.,1.)*A.y*(1.-s.a);s.rgb=s.rgb*s.a+film(f1,S1,z,false)*w*.8;s.a+=w;s.rgb/=max(s.a,1e-3);}if(A.x>0.&&clip.y<.5&&s.a<1.){float w=clamp(.5-box(z,C0,clip.x),0.,1.)*A.x*(1.-s.a);s.rgb=s.rgb*s.a+film(f0,S0,z,false)*w*.8;s.a+=w;s.rgb/=max(s.a,1e-3);}a+=vec4(s.rgb*s.a,s.a);}a/=3.;float k=flo.y*exp(-dep/flo.z);c=mix(c,a.rgb*.62,a.a*k*.95);}
  float edge=ss(-14.,3.,dep);c+=vec3(.78,.86,1.)*edge*flo.y*(max(wv,0.)*max(wv,0.)*.55+max(wv,0.)*.05);}
 vec4 m=look(p,q);c=mix(c,m.rgb,m.a);
 if(heat>0.){float h=heat*exp(-distance(p,hot.xy)/hot.z);c+=vec3(1.,.40,.13)*h*(m.a*.55*dot(m.rgb,vec3(.33))+.05);}
 o=vec4(c,1);}`;

window.Metal = (canvas) => {
  const gl = canvas.getContext('webgl2', {alpha: false, antialias: false, depth: false, stencil: false, powerPreference: 'high-performance'}); if (!gl) return null;
  if (!gl.getExtension('EXT_color_buffer_float') && !gl.getExtension('EXT_color_buffer_half_float')) return null;
  const ext = gl.getExtension('KHR_parallel_shader_compile'), par = (t, f) => { gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, f); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, f === gl.NEAREST ? f : gl.LINEAR); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE); };
  const sh = (t, s) => { const x = gl.createShader(t); gl.shaderSource(x, s); gl.compileShader(x); return x; };
  const prog = (fs) => { const p = gl.createProgram(), a = sh(gl.VERTEX_SHADER, VS), b = sh(gl.FRAGMENT_SHADER, fs); gl.attachShader(p, a); gl.attachShader(p, b); gl.linkProgram(p); return {p, a, b, u: {}}; };
  const P = {dec: prog(DEC), field: prog(FIELD), show: prog(SHOW)}; let state = 0;
  const U = (P, n) => (n in P.u ? P.u[n] : (P.u[n] = gl.getUniformLocation(P.p, n)));
  const tex = () => { const t = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, t); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array([0, 0, 0, 255])); par(t, gl.LINEAR); return t; };
  gl.bindVertexArray(gl.createVertexArray()); gl.pixelStorei(gl.UNPACK_COLORSPACE_CONVERSION_WEBGL, gl.NONE);
  const films = [], slot = (i) => films[i] || (films[i] = {t: tex(), stale: true, mip: false}), mat = tex(), mdr = tex(), fld = gl.createTexture(), fb = gl.createFramebuffer(), shp = gl.createTexture(); let raw = null, rg = null, box = [0, 0, 1, 1], hasShape = false, W = 1, H = 1, q = 1, fw = 1, fh = 1, fq = .5;
  const api = {
    failed: false, ND, NL, NR, gl,
    ready() {
      if (state) return state > 0; if (gl.isContextLost()) return false;
      if (ext && !Object.values(P).every((x) => gl.getProgramParameter(x.p, ext.COMPLETION_STATUS_KHR))) return false;
      for (const x of Object.values(P)) if (!gl.getProgramParameter(x.p, gl.LINK_STATUS)) { console.warn('metal.js', gl.getShaderInfoLog(x.b) || gl.getProgramInfoLog(x.p)); state = -1; api.failed = true; return false; }
      state = 1; return true;
    },
    size(w, h, k) { W = w; H = h; q = k; canvas.width = Math.round(w * k); canvas.height = Math.round(h * k); fq = Math.max(.3, k * .5); fw = Math.round(w * fq); fh = Math.round(h * fq); gl.bindTexture(gl.TEXTURE_2D, fld); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA16F, fw, fh, 0, gl.RGBA, gl.HALF_FLOAT, null); par(fld, gl.LINEAR); gl.bindFramebuffer(gl.FRAMEBUFFER, fb); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, fld, 0); if (!gl.isContextLost() && gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE) api.failed = true; },
    matcap(im, i) { gl.bindTexture(gl.TEXTURE_2D, i ? mdr : mat); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, im); gl.generateMipmap(gl.TEXTURE_2D); par(0, gl.LINEAR); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR); },
    shape(im, m) { raw = im; rg = [m.d, m.T]; box = m.box; },
    film(i, el) { try { const s = slot(i); gl.bindTexture(gl.TEXTURE_2D, s.t); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, el); s.stale = true; return true; } catch (_) { return false; } },
    render(s) {
      if (raw) {                                                          // the packed letters are unpacked once, on the GPU
        const t = tex(); gl.bindTexture(gl.TEXTURE_2D, t); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, raw); par(t, gl.NEAREST); const w = raw.naturalWidth || raw.width, h = (raw.naturalHeight || raw.height) / 2;
        gl.bindTexture(gl.TEXTURE_2D, shp); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA16F, w, h, 0, gl.RGBA, gl.HALF_FLOAT, null); par(shp, gl.LINEAR); gl.bindFramebuffer(gl.FRAMEBUFFER, fb); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, shp, 0);
        gl.viewport(0, 0, w, h); gl.useProgram(P.dec.p); gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, t); gl.uniform1i(U(P.dec, 't'), 0); gl.uniform2f(U(P.dec, 'rg'), rg[0], rg[1]); gl.drawArrays(gl.TRIANGLES, 0, 3); gl.deleteTexture(t); raw = null; hasShape = true;
      }
      const f = P.field, nd = Math.min(ND, s.drops.length / 4), nl = Math.min(NL, s.links.length / 8);
      gl.bindFramebuffer(gl.FRAMEBUFFER, fb); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, fld, 0); gl.viewport(0, 0, fw, fh); gl.useProgram(f.p); gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, shp); gl.uniform1i(U(f, 'shp'), 0);
      gl.uniform2f(U(f, 'V'), W, fh / fq); gl.uniform1f(U(f, 'q'), fq); gl.uniform1f(U(f, 'K'), s.k || 40); gl.uniform1i(U(f, 'nd'), nd); gl.uniform1i(U(f, 'nl'), nl);
      if (nd) { gl.uniform4fv(U(f, 'D'), new Float32Array(s.drops.slice(0, nd * 4))); gl.uniform2fv(U(f, 'Ds'), new Float32Array(s.shape.slice(0, nd * 2))); }
      if (nl) { const a = new Float32Array(nl * 4), b = new Float32Array(nl * 4); for (let i = 0; i < nl; i++) for (let j = 0; j < 4; j++) { a[i * 4 + j] = s.links[i * 8 + j]; b[i * 4 + j] = s.links[i * 8 + 4 + j]; } gl.uniform4fv(U(f, 'La'), a); gl.uniform4fv(U(f, 'Lb'), b); }
      const g = hasShape && s.glyph; gl.uniform4f(U(f, 'G'), g ? g.x : 0, g ? g.y : 0, g ? g.w : 0, 0); if (g) { gl.uniform4fv(U(f, 'Gb'), box); gl.uniform4f(U(f, 'Gm'), g.front, g.melt || 0, g.thin || 0, s.t); gl.uniform1f(U(f, 'Gg'), g.ghost || 0); gl.uniform1f(U(f, 'Gg2'), g.fall || 0); }
      const rs = (s.rings || []).slice(0, NR); gl.uniform1i(U(f, 'nr'), rs.length); if (rs.length) { gl.uniform4fv(U(f, 'Ra'), new Float32Array(rs.flatMap((r) => [r.x, r.y, r.hw, r.hh]))); gl.uniform4fv(U(f, 'Rb'), new Float32Array(rs.flatMap((r) => [r.corner, r.tube, r.front ?? 1e5, r.lag || 0]))); gl.uniform4fv(U(f, 'Rc'), new Float32Array(rs.flatMap((r) => [r.ghost || 0, s.t, r.young || 0, 0]))); }
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      const c = P.show; gl.bindFramebuffer(gl.FRAMEBUFFER, null); gl.viewport(0, 0, canvas.width, canvas.height); gl.useProgram(c.p);
      const none = [0, 0, 1, 1], A = s.a, B = s.b, ta = slot(A ? A.i : B ? B.i : 0), tb = slot(B ? B.i : A ? A.i : 0);
      [['fld', fld], ['mat', mat], ['f0', ta.t], ['f1', tb.t], ['mdr', mdr]].forEach(([n, t], i) => { gl.activeTexture(gl.TEXTURE0 + i); gl.bindTexture(gl.TEXTURE_2D, t); gl.uniform1i(U(c, n), i); });
      gl.activeTexture(gl.TEXTURE3); if (s.mirror > 0) { if (tb.stale || !tb.mip) gl.generateMipmap(gl.TEXTURE_2D); if (!tb.mip) gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR); tb.mip = true; tb.stale = false; } else if (tb.mip) { gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR); tb.mip = false; }
      gl.uniform2f(U(c, 'V'), W, canvas.height / q); gl.uniform1f(U(c, 'q'), q); gl.uniform1f(U(c, 'T'), s.t); gl.uniform4fv(U(c, 'S0'), A ? A.rect : none); gl.uniform4fv(U(c, 'S1'), B ? B.rect : none); gl.uniform4fv(U(c, 'C0'), A && A.clip || none); gl.uniform4fv(U(c, 'C1'), B && B.clip || none); gl.uniform2f(U(c, 'A'), A ? A.alpha : 0, B ? B.alpha : 0);
      gl.uniform4f(U(c, 'clip'), A ? A.corner || 0 : 0, A && A.clip ? 0 : 1, B ? B.corner || 0 : 0, B && B.clip ? 0 : 1); gl.uniform4fv(U(c, 'pol'), s.pool || [0, 0, 0, 0]); gl.uniform3f(U(c, 'flo'), s.floor ? s.floor.y : 0, s.floor ? s.floor.k : 0, s.floor ? s.floor.fade : 1);
      const R4 = new Float32Array(32); (s.ripples || []).slice(-8).forEach((x, i) => { R4[i * 4] = x.x; R4[i * 4 + 1] = x.y || 0; R4[i * 4 + 2] = x.age; R4[i * 4 + 3] = x.amp; }); gl.uniform4fv(U(c, 'rip'), R4); gl.uniform1f(U(c, 'lens'), s.lens || 0); gl.uniform1f(U(c, 'glow'), s.glow || 14); gl.uniform4f(U(c, 'mir'), s.mirror || 0, ...(s.look || [.50, .52, 3.6])); gl.uniform1f(U(c, 'heat'), s.heat ? s.heat[3] : 0); gl.uniform3f(U(c, 'hot'), s.heat ? s.heat[0] : 0, s.heat ? s.heat[1] : 0, s.heat ? s.heat[2] : 1);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    },
  };
  return api;
};
})();
