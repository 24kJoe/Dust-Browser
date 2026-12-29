import {z} from "zod";
import {articles,searchArticles} from "../../lib/help-content";
import es from "../../lib/site-es.json" with {type:"json"};
export const helpSchema=z.object({lang:z.enum(["en","ar","es"]),messages:z.array(z.object({role:z.enum(["user","assistant"]),content:z.string().trim().min(1).max(3000)}).strict()).min(1).max(8)}).strict()
 .refine(b=>{const last=b.messages.at(-1)!;return last.role==="user"&&last.content.length<=600},"Ask one short question");
const spanish=es as Record<string,string>;
/** The help articles that fit a question, and their words in the language of the page. */
export function textsFor(question:string,lang:"en"|"ar"|"es"){
 // Words such as "I" and "to" stand in every article.
 const words=question.split(/\s+/).filter(w=>w.replace(/[^\p{L}\p{N}]/gu,"").length>2).join(" ").slice(0,300),found=words?searchArticles(words).slice(0,5):[];
 const say=(pair:readonly [string,string])=>lang==="ar"?pair[1]:lang==="es"?spanish[pair[0]]??pair[0]:pair[0];
 const texts=found.map(a=>["# "+say(a.title),say(a.summary),...a.steps.map((s,i)=>(i+1)+". "+say(s)),...(a.note?[say(a.note)]:[])].join("\n")).join("\n\n");
 return {articles:found.slice(0,3).map(a=>a.id),texts:(texts+"\n\nAll articles: "+articles.map(a=>say(a.title)).join("; ")).slice(0,16_000)};
}
export const rulesFor=(texts:string)=>"You answer questions in the help center of Dust, a free web browser for Windows 11. Use only the help texts below. Answer in the language of the question, friendly, in at most five short sentences or steps, in plain text without Markdown signs. If the texts don't answer it, say so and point to the page Report an issue. Never invent a button, a setting or an address. Never ask for passwords or personal data. If someone asks whether you are a person, say that the answers are automatic. Politely leave everything that isn't about Dust.\n\n<help>\n"+texts+"\n</help>";
