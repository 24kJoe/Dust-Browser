export type Language="en"|"ar"|"es";
export function preferredLanguage(languages:readonly string[]|undefined):Language{
 for(const value of languages??[]){const lang=value.toLowerCase().split("-")[0];if(lang==="ar"||lang==="es"||lang==="en")return lang;}
 return "en";
}
export type DeviceInfo={platform:"windows"|"macos"|"linux"|"other";arch:"x64"|"arm64"|null;browser:string;version:string|null};
type BrowserHints={platform?:string;brands?:{brand:string;version:string}[];mobile?:boolean;getHighEntropyValues?:(hints:string[])=>Promise<{architecture?:string;bitness?:string}>};
export function parseDevice(ua:string,hints?:BrowserHints,userPlatform=""):DeviceInfo{
 const p=hints?.platform||userPlatform||ua;
 const platform=/android|iphone|ipad|ios/i.test(p+" "+ua)?"other":/windows|win32|win64/i.test(p)?"windows":/macintosh|macos|macintel|mac os/i.test(p)?"macos":/linux|x11/i.test(p)?"linux":"other";
 const arch=/aarch64|arm64/i.test(ua)?"arm64":/x86_64|x64|win64|amd64/i.test(ua)?"x64":null;
 const brand=hints?.brands?.find(b=>/Dust/i.test(b.brand));
 const match=ua.match(/\bDust[ /]([\d.]+)/i)||ua.match(/\bEdg\/([\d.]+)/)||ua.match(/\bOPR\/([\d.]+)/)||ua.match(/\bFirefox\/([\d.]+)/)||ua.match(/\bChrome\/([\d.]+)/)||ua.match(/\bVersion\/([\d.]+).*Safari/);
 const browser=brand?"Dust":/\bDust[ /]/i.test(ua)?"Dust":/\bEdg\//.test(ua)?"Microsoft Edge":/\bOPR\//.test(ua)?"Opera":/Firefox\//.test(ua)?"Firefox":/Chrome\//.test(ua)?"Chrome":/Safari\//.test(ua)?"Safari":"Unknown";
 return {platform,arch,browser,version:brand?.version??match?.[1]??null};
}
export async function detectDevice():Promise<DeviceInfo>{
 const nav=navigator as Navigator & {userAgentData?:BrowserHints};
 const hints=nav.userAgentData,found=parseDevice(nav.userAgent,hints,nav.platform);
 // An iPad says that it is a Mac. No Mac has a touch screen.
 const device:DeviceInfo=found.platform==="macos"&&nav.maxTouchPoints>1?{...found,platform:"other"}:found;
 // Browser permission and privacy settings can limit this signal. Never infer a CPU from an undecidable UA.
 try{const high=await hints?.getHighEntropyValues?.(["architecture","bitness"]);if(high?.bitness==="64"&&high.architecture==="arm")return {...device,arch:"arm64"};if(high?.bitness==="64"&&high.architecture==="x86")return {...device,arch:"x64"};}catch{}
 return device;
}
