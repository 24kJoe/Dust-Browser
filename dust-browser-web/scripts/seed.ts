import {config} from "dotenv";
import {database} from "../src/server/db/client";
import {posts} from "../src/server/db/schema";
import {posts as initialPosts} from "../src/lib/blog-content";
config({path:".env.local",quiet:true});config({quiet:true});
try{
 const db=database(process.env);
 for(const post of initialPosts)await db.insert(posts).values({id:crypto.randomUUID(),slug:post.id,category:post.category,image:post.image,title:[...post.title],description:[...post.description],paragraphs:post.paragraphs.map(p=>({title:[...p.title],body:[...p.body]})),status:"published",publishedAt:new Date()}).onConflictDoNothing({target:posts.slug});
 console.log("Initial Dust articles seeded (existing edits preserved).");
}catch{console.error("Seed failed. Check your private database configuration and run migrations.");process.exitCode=1;}
