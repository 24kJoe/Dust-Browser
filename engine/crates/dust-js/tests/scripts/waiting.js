var show = (v, d=0) => { try {
  if (typeof v === 'string') return d ? JSON.stringify(v) : v;
  if (typeof v === 'bigint') return v + 'n';
  if (Object.is(v,-0)) return '-0';
  if (v === null || typeof v !== 'object') return typeof v === 'function' ? 'fn ' + v.name : String(v);
  if (d > 4) return '…';
  if (v instanceof Error) return v.name + ': ' + (v.message ? 'msg' : '');
  if (Array.isArray(v)) { let o=[]; for (let i=0;i<v.length;i++) o.push(i in v ? show(v[i],d+1) : '<hole>'); return '[' + o.join(',') + ']'; }
  if (v instanceof Map) return 'Map' + show([...v],d+1); if (v instanceof Set) return 'Set' + show([...v],d+1);
  if (v instanceof RegExp || v instanceof Date) return String(v);
  if (ArrayBuffer.isView(v) && !(v instanceof DataView)) return v.constructor.name + show(Array.from(v),d+1);
  return '{' + Reflect.ownKeys(v).map(k => String(k) + ':' + show(v[k],d+1)).join(',') + '}';
} catch (e) { return 'show failed ' + e } };
var t = (f) => { let r; try { r = show(f()) } catch (e) { r = 'throws ' + (e && e.name) } print(String(f).replace(/\s+/g,' ').slice(0,150) + ' => ' + r); };
t(()=>{ function* g(){ yield 1; yield 2; return 3 } return [[...g()],Array.from(g()),(()=>{let [a]=g(); return a})()] });
t(()=>{ let log=[]; function* g(){ try { yield 1; yield 2 } finally { log.push('c') } } for (let x of g()) break; let [a]=g(); return log });
t(()=>{ function* a(){ let r=yield* b(); yield r } function* b(){ let x=yield 1; return x*2 } let i=a(); return [i.next(),i.next(4),i.next()] });
t(()=>{ function* a(){ try { yield 1 } catch(e){ yield 'c'+e } } let i=a(); i.next(); return [i.throw(5),i.next(),(()=>{try{i.throw(6)}catch(e){return e}})()] });
t(()=>{ function* a(){ yield* [1,2]; yield* 'ab' } return [...a()] }); t(()=>{ function* g(){ yield this.x } return [...g.call({x:4})] }); t(()=>{ function* g(){} new g }); t(()=>{ let i=(function*(){ i.next() })(); i.next() });
t(()=>{ function* a(){ try { yield 1 } finally { yield 2 } } let i=a(); i.next(); return [i.return(9),i.next(),i.next()] }); t(()=>{ function* in_(){ try { yield 1 } finally { L.push('x') } } let L=[]; function* o(){ yield* in_() } let i=o(); i.next(); return [i.return(3),L] });
t(()=>{ let i={from:1,to:3,[Symbol.iterator](){ let c=this.from,t=this.to; return {next:()=>c<=t?{done:false,value:c++}:{done:true},return(){ i.closed=1; return {} }} }}; let r=[...i]; for (let x of i) break; return [r,i.closed] });
t(()=>{ let it=[1,2,3][Symbol.iterator](); it.next(); return [...it] }); t(()=>{ let it=new Map([[1,2]]).entries(); return [it[Symbol.toStringTag]!==undefined,it.next(),it.next()] }); t(()=>{ let it=[1,2,3].values(); for (let x of it) break; return it.next() });
t(()=>Iterator.from([1,2,3,4]).filter(x=>x%2).map(x=>x*2).toArray()); t(()=>[1,2,3].values().take(2).toArray()); t(()=>[1,2,3].values().drop(1).reduce((a,b)=>a+b)); t(()=>[[1,2],[3]].values().flatMap(x=>x).toArray()); t(()=>new Set([1,2]).values().some(x=>x>1));
t(()=>{ let p=new Proxy({a:1},{get:(t,k,r)=>k in t?t[k]:'no '+String(k),has:()=>true,set(t,k,v){t[k]=v*2;return true},deleteProperty(t,k){delete t[k];return true},ownKeys:()=>['a','z'],getOwnPropertyDescriptor:(t,k)=>({value:1,enumerable:true,configurable:true})}); p.q=4; return [p.a,p.b,'x' in p,p.q,Object.keys(p),{...p}] });
t(()=>{ let p=new Proxy(function(a){return a},{apply:(t,th,a)=>t(...a)+1,construct:(t,a)=>({n:a[0]})}); return [p(1),new p(5),typeof p,p.call(null,2)] }); t(()=>{ let {proxy,revoke}=Proxy.revocable({},{}); revoke(); proxy.a }); t(()=>{ 'use strict'; new Proxy({},{set:()=>false}).a=1 }); t(()=>Array.isArray(new Proxy([],{}))); t(()=>new Proxy([1,2,3],{}).map(x=>x+1)); t(()=>JSON.stringify(new Proxy({a:[1]},{})));
t(()=>[Reflect.ownKeys({b:1,1:1,[Symbol.iterator]:1}),Reflect.has({a:1},'a'),Reflect.apply(Math.max,null,[1,2]),Reflect.construct(Date,[0]).getTime(),Reflect.getPrototypeOf([])===Array.prototype,Reflect.defineProperty(Object.freeze({}),'a',{value:1})]);
t(()=>Reflect.construct(function(){ this.t=new.target===Array },[],Array).t); t(()=>[Object.prototype.toString.call(null),Object.prototype.toString.call([]),Object.prototype.toString.call(function(){}),Object.prototype.toString.call(new Date),String(new Map),String(Math),String(function*(){}()),String(Promise.resolve())]);
t(()=>[new Number(5)+1,new String('ab').length,new String('ab')[1],Object('a') instanceof String,typeof Object(1n),new Boolean(false)?1:2,Object.keys(new String('ab'))]); t(()=>{ 'use strict'; 'abc'.length=1 }); t(()=>{ 'use strict'; 'abc'.foo=1 }); t(()=>{ 'abc'.foo=1; return 'ok' });
t(()=>{ let e=new Error('m',{cause:5}); return [e.message,e.cause,Object.keys(e),e.toString(),typeof e.stack,new AggregateError([1],'z').errors,RangeError.prototype.name,Object.getPrototypeOf(TypeError)===Error,TypeError('x').message] });
t(()=>[isNaN.name,Array.prototype.map.length,Array.prototype.map.name,(class{static a(){}}).a.name,Object.getOwnPropertyDescriptor(class{get x(){return 1}}.prototype,'x').get.name,Symbol.iterator.toString(),[][Symbol.iterator]===[].values,Array.prototype.forEach.toString()]); t(()=>new ([].map)); t(()=>Object.getOwnPropertyNames(class{static x=1;static y(){}})); t(()=>Object.getOwnPropertyNames(function(a){}).filter(x=>x!=='arguments'&&x!=='caller'));
t(()=>[new Intl.NumberFormat('en-US').format(1234.5),(0.256).toLocaleString('en-US',{style:'percent'}),(1234.5).toLocaleString('en-US',{style:'currency',currency:'EUR'}),(5).toLocaleString('en-US',{minimumFractionDigits:2}),(1.005).toLocaleString('en-US'),(-1234).toLocaleString('en-US'),new Intl.NumberFormat('en-US',{notation:'compact'}).format(1234),new Intl.NumberFormat('en-US',{notation:'compact'}).format(12345678),new Intl.NumberFormat('en-US',{maximumSignificantDigits:3}).format(123456),new Intl.PluralRules('en-US').select(1),new Intl.PluralRules('en-US',{type:'ordinal'}).select(22),new Intl.ListFormat('en',{type:'conjunction'}).format(['a','b','c']),new Intl.RelativeTimeFormat('en',{numeric:'auto'}).format(-1,'day'),new Intl.RelativeTimeFormat('en').format(3,'hours')]);
t(()=>{ let d=new Date(Date.UTC(2024,2,5,15,4,9)), z={timeZone:'UTC'}; return [d.toLocaleDateString('en-US',z),d.toLocaleTimeString('en-US',z).replace(/\s/g,' '),d.toLocaleString('en-US',z).replace(/\s/g,' '),d.toLocaleDateString('en-US',{...z,month:'long',day:'numeric',year:'numeric'}),d.toLocaleDateString('en-US',{...z,weekday:'short',month:'short',day:'numeric'}),d.toLocaleDateString('en-US',{...z,month:'2-digit',day:'2-digit',year:'numeric'}),d.toLocaleTimeString('en-US',{...z,hour:'2-digit',minute:'2-digit',hour12:false}),d.toLocaleDateString('en-US',{...z,dateStyle:'medium'}),d.toLocaleDateString('en-US',{...z,month:'long'}),d.toLocaleDateString('en-US',{...z,weekday:'long',year:'numeric',month:'long',day:'numeric'})] });
t(()=>['z10','z2','Ä','a','B'].sort(new Intl.Collator('en',{numeric:true}).compare)); t(()=>['b','a','C','ä','Z','z'].sort((a,b)=>a.localeCompare(b))); t(()=>structuredCloneMissing);
var log=(...a)=>print('  ',...a.map(x=>show(x)));
log('sync 1');
Promise.resolve(1).then(v=>{ log('p1',v); throw new Error('e') }).catch(e=>log('caught',e.message)).finally(()=>log('fin')).then(v=>log('after',v));
(async()=>{ log('a1'); await 0; log('a2'); await new Promise(r=>r()); log('a3'); return 'ret' })().then(v=>log(v));
Promise.allSettled([1,Promise.reject(2)]).then(v=>log('settled',v)); Promise.any([Promise.reject(1),2]).then(v=>log('any',v)); Promise.any([Promise.reject(1)]).catch(e=>log(e.name,e.errors)); Promise.race([new Promise(()=>{}),3]).then(v=>log('race',v)); Promise.all([]).then(v=>log('empty',v)); Promise.all([1,Promise.reject('no')]).catch(v=>log('all',v));
(async()=>{ async function* g(){ try { yield 1; yield Promise.resolve(2); yield 3 } finally { log('ag closed') } } for await (let x of g()) { log('ag',x); if (x==2) break } let i=g(); log(await i.next(),await i.return('r'),await i.next()); let j=g(); log(await Promise.all([j.next(),j.next(),j.next(),j.next()])); for await (let x of [Promise.resolve('s'),'t']) log(x); try { for await (let x of [Promise.reject('bad')]) ; } catch(e){ log('rej',e) } async function* d(){ yield* g() } let r=[]; for await (let x of d()) r.push(x); log(r) })();
(async()=>{ try { await (async()=>{ throw new TypeError('q') })() } catch(e){ log('t',e.name) } finally { log('f') } let o={then(r){ r('thenable') }}; log(await o); let [a,b]=await Promise.all([o,(async()=>5)()]); log(a,b) })();
class P extends Promise{}; log(P.resolve(1) instanceof P, P.resolve(1).then(()=>{}) instanceof P, new Promise(()=>{}).then.length); t(()=>Promise()); t(()=>new Promise());
let {promise,resolve}=Promise.withResolvers(); promise.then(v=>log('wr',v)); resolve(8); resolve(9);
new Promise((_, r)=>r(1)).then(()=>log('never'),e=>log('second',e)); new Promise(r=>{ r(Promise.reject('inner')) }).catch(e=>log(e)); Promise.resolve().then(()=>log('m1')).then(()=>log('m2')).then(()=>log('m3')); Promise.resolve().then(()=>Promise.resolve()).then(()=>log('m4'));
(async()=>{ let s=''; for (let i=0;i<3;i++) { s+=await i; (()=>{ s+='.' })() } log(s); const f=async (a,{b}={b:2})=>a+b; })().catch(e=>log('x',e.name));
log('sync end');
{
  // What waits for a promise is not thrown away while its function runs.
  const busy = (n) => { let a = []; for (let i = 0; i < 3000; i++) a = [{ i }, a[0]]; return n };
  Promise.resolve(1).then(busy).then((v) => print('busy', v));
  Promise.reject(2).catch(busy).finally(() => busy()).then((v) => print('busy', v));
  ({ then(f) { busy(); f(3) } }).then((v) => print('busy', v));
  Promise.resolve({ then(f) { busy(); f(4) } }).then((v) => print('busy', v));
  (async () => { print('busy', await Promise.resolve(5).then(busy)) })();
  class P extends Promise {} P.resolve(6).then(busy).then((v) => print('busy', v));
  (async () => { async function* g() { yield busy(7); yield busy(8) } for await (const v of g()) print('busy', v) })();
}
