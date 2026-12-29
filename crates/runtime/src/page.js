let q={v:{}},busy=0,tm,ev,lost=0;
const $=i=>document.getElementById(i),toast=t=>{const e=$('toast');e.textContent=t;e.classList.add('on');clearTimeout(e.t);e.t=setTimeout(()=>e.classList.remove('on'),3000)};
const get=e=>e.type=='checkbox'?''+e.checked:e.value,put=(e,v)=>{if(get(e)!==v)e.type=='checkbox'?e.checked=v=='true':e.value=v};
function morph(a,b){
  let at=a.firstChild;
  for(const n of [...b.childNodes]){
    let o=n.id?[...a.children].find(e=>e.id==n.id):at&&!at.id&&at.nodeName==n.nodeName?at:null;
    if(o&&o.nodeName!=n.nodeName)o=null;
    if(!o){a.insertBefore(n,at);if(n.querySelectorAll)[n,...n.querySelectorAll('[data-v]')].forEach(fresh);continue}
    if(o!=at)a.insertBefore(o,at);
    at=o.nextSibling;
    if(n.nodeType==3){if(o.data!=n.data)o.data=n.data;continue}
    if(n.nodeType!=1)continue;
    for(const x of [...o.attributes])if(!n.hasAttribute(x.name)&&x.name!='data-in')o.removeAttribute(x.name);
    for(const x of n.attributes)if(o.getAttribute(x.name)!=x.value)o.setAttribute(x.name,x.value);
    if(n.nodeName!='TEXTAREA')morph(o,n);
    fresh(o);
  }
  while(at){const n=at.nextSibling;at.remove();at=n}
}
function fresh(e){if(e.dataset&&e.dataset.v!==undefined&&!(e.id in q.v))put(e,e.dataset.v)}
async function send(){
  clearTimeout(tm);
  if(busy||!(q.c||q.p||q.t||Object.keys(q.v).length))return;
  const e=q;q={v:{}};busy=1;
  const b=new URLSearchParams({s:SID});for(const i in e.v)b.append('v.'+i,e.v[i]);if(e.c)b.append('c',e.c);if(e.p)b.append('p',e.p);
  try{
    const r=await fetch('/_kin',{method:'POST',body:b});
    if(r.status==410)return location.reload();
    const h=n=>decodeURIComponent(r.headers.get(n)||''),t=document.createElement('template');
    t.innerHTML=await r.text();
    if(r.ok){
      const p=h('x-path'),to=p&&p!=decodeURIComponent(location.pathname);await change(()=>{morph($('all'),t.content);look()},to);
      document.title=h('x-title');
      if(p&&p!=decodeURIComponent(location.pathname)){history.pushState(0,'',encodeURI(p));scrollTo(0,0)}else if(e.p)scrollTo(0,0);
      if(h('x-say'))toast(h('x-say'));every(+h('x-every'));
    }else toast(t.content.textContent);
    lost=0;
  }catch{if(!lost)toast('The connection is lost.');lost=1;for(const i in e.v)if(!(i in q.v))q.v[i]=e.v[i];q.c??=e.c;q.p??=e.p;q.t=1;setTimeout(send,1500);busy=0;return}
  busy=0;send();
}
const every=s=>{clearTimeout(ev);if(s>0)ev=setTimeout(()=>{q.t=1;send()},s*1000)};
addEventListener('input',e=>{const t=e.target;if(t.dataset.s!==undefined)return sift(t);if(t.dataset.v===undefined)return;q.v[t.id]=get(t);clearTimeout(tm);tm=setTimeout(send,/checkbox|select/.test(t.type)?0:200)});
addEventListener('click',e=>{
  const a=e.target.closest('a'),b=e.target.closest('button');
  if(b&&b.dataset.m!==undefined){b.parentNode.classList.toggle('open');return}
  if(b&&b.dataset.c!==undefined){navigator.clipboard.writeText(b.previousSibling.textContent).then(()=>{b.textContent='Copied';setTimeout(()=>b.textContent='Copy',1500)},()=>{const r=document.createRange();r.selectNodeContents(b.previousSibling);getSelection().removeAllRanges();getSelection().addRange(r);toast('Selected: press Ctrl+C')})}
  else if(b&&b.dataset.t!==undefined){q.v[b.parentNode.id]=b.dataset.t;send()}
  else if(b&&b.dataset.h){const h=[...document.querySelectorAll('[id="'+b.dataset.h+'"]')].find(h=>h.offsetParent);if(h)h.scrollIntoView({behavior:matchMedia('(prefers-reduced-motion:reduce)').matches?'auto':'smooth'})}
  else if(b){q.c=b.id;send()}
  else if(a&&!a.download&&a.getAttribute('href').startsWith('/')&&!a.getAttribute('href').startsWith('//')&&!(e.ctrlKey||e.metaKey||e.shiftKey||e.button)){e.preventDefault();q.p=a.getAttribute('href');send()}
});
addEventListener('keydown',e=>{const t=e.target;if(e.key!='Enter'||t.nodeName!='INPUT')return;
  if(t.dataset.s!==undefined){const a=[...t.closest('aside,main').querySelectorAll('a')].find(a=>!a.hidden&&t.compareDocumentPosition(a)&4);if(a)a.click();return}
  const s=t.closest('.row,.card,aside,main'),b=[...s.querySelectorAll('button.b')].find(b=>t.compareDocumentPosition(b)&4);if(b)b.click()});
function sift(t){const w=t.value.toLowerCase().trim().split(/\s+/);t.closest('aside,main').querySelectorAll('a').forEach(a=>{if(!(t.compareDocumentPosition(a)&4))return;const s=(typeof words=='function'?words(a):'')+a.textContent.toLowerCase(),y=w.every(x=>s.includes(x));a.hidden=!y;a.style.display=y?'':'none'})}
const seen=new IntersectionObserver(l=>l.forEach(e=>{if(e.isIntersecting){e.target.dataset.in='';seen.unobserve(e.target)}})),look=()=>document.querySelectorAll('.m:not([data-in])').forEach(e=>seen.observe(e));
const change=(f,far)=>far&&document.startViewTransition&&!matchMedia('(prefers-reduced-motion:reduce)').matches?document.startViewTransition(f).updateCallbackDone:f();
look();
function mark(){const t=[...document.querySelectorAll('.toc')].find(t=>t.offsetParent);if(!t)return;const m=t.parentNode;let now=0;m.querySelectorAll('h2[id]').forEach((h,i)=>{if(h.getBoundingClientRect().top<innerHeight*.3)now=i});if(scrollY>9&&scrollY+innerHeight>=document.documentElement.scrollHeight-4)now=t.querySelectorAll('button').length-1;t.querySelectorAll('button').forEach((b,i)=>b.classList.toggle('on',i==now))}
addEventListener('scroll',mark,{passive:true});new MutationObserver(mark).observe($('all'),{childList:true,subtree:true});mark();
