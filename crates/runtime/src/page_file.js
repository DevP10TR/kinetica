const arts=[...document.querySelectorAll('main[data-p]')],find=p=>arts.find(a=>a.dataset.p==p);
const words=a=>{const m=find(a.getAttribute('href'));return m?m.textContent.toLowerCase():''};
function open_(){change(turn,ready);ready=1}
let ready=0;
function turn(){
  const now=find(decodeURIComponent(location.hash.slice(1)))||arts[0];
  arts.forEach(a=>a.hidden=a!=now);
  document.querySelectorAll('a').forEach(a=>a.classList.toggle('on',a.getAttribute('href')==now.dataset.p));
  document.title=now.dataset.t;scrollTo(0,0);
}
send=()=>{if(q.p)location.hash=q.p;q={v:{}}};
addEventListener('hashchange',open_);open_();
