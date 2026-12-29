addEventListener('popstate',()=>{q.p=decodeURIComponent(location.pathname);send()});
addEventListener('pagehide',()=>navigator.sendBeacon('/_kin',new URLSearchParams({s:SID,x:1})));
addEventListener('pageshow',e=>{if(e.persisted)location.reload()});
setInterval(()=>{q.t=1;send()},20000);every(EVERY);if(SAY)toast(SAY);
