import {pgTable,text,timestamp,boolean,integer,bigint,jsonb,pgEnum,uniqueIndex,index} from "drizzle-orm/pg-core";
import type {PostInput,ReleaseInput} from "../../lib/cms";
const dates=()=>({createdAt:timestamp("created_at",{withTimezone:true}).defaultNow().notNull(),updatedAt:timestamp("updated_at",{withTimezone:true}).defaultNow().notNull()});
export const user=pgTable("user",{id:text("id").primaryKey(),name:text("name").notNull(),email:text("email").notNull().unique(),emailVerified:boolean("email_verified").notNull().default(false),image:text("image"),role:text("role").notNull().default("user"),...dates()});
export const session=pgTable("session",{id:text("id").primaryKey(),expiresAt:timestamp("expires_at",{withTimezone:true}).notNull(),token:text("token").notNull().unique(),ipAddress:text("ip_address"),userAgent:text("user_agent"),userId:text("user_id").notNull().references(()=>user.id,{onDelete:"cascade"}),...dates()},t=>[index("session_user_idx").on(t.userId)]);
export const account=pgTable("account",{id:text("id").primaryKey(),accountId:text("account_id").notNull(),providerId:text("provider_id").notNull(),userId:text("user_id").notNull().references(()=>user.id,{onDelete:"cascade"}),accessToken:text("access_token"),refreshToken:text("refresh_token"),idToken:text("id_token"),accessTokenExpiresAt:timestamp("access_token_expires_at",{withTimezone:true}),refreshTokenExpiresAt:timestamp("refresh_token_expires_at",{withTimezone:true}),scope:text("scope"),password:text("password"),...dates()},t=>[index("account_user_idx").on(t.userId),uniqueIndex("account_provider_unique").on(t.providerId,t.accountId)]);
export const verification=pgTable("verification",{id:text("id").primaryKey(),identifier:text("identifier").notNull(),value:text("value").notNull(),expiresAt:timestamp("expires_at",{withTimezone:true}).notNull(),...dates()},t=>[index("verification_identifier_idx").on(t.identifier)]);
export const rateLimit=pgTable("rate_limit",{id:text("id").primaryKey(),key:text("key").notNull().unique(),count:integer("count").notNull(),lastRequest:bigint("last_request",{mode:"number"}).notNull()});
export const publicationStatus=pgEnum("publication_status",["draft","published","archived"]);
const contentDates=()=>({...dates(),revision:integer("revision").notNull().default(1),publishedAt:timestamp("published_at",{withTimezone:true}),status:publicationStatus("status").notNull().default("draft")});
export const posts=pgTable("posts",{id:text("id").primaryKey(),slug:text("slug").notNull().unique(),category:text("category").$type<PostInput["category"]>().notNull(),image:text("image").$type<PostInput["image"]>().notNull(),title:jsonb("title").$type<PostInput["title"]>().notNull(),description:jsonb("description").$type<PostInput["description"]>().notNull(),paragraphs:jsonb("paragraphs").$type<PostInput["paragraphs"]>().notNull(),...contentDates()},t=>[index("posts_public_idx").on(t.status,t.publishedAt)]);
export const releases=pgTable("release_notes",{id:text("id").primaryKey(),version:text("version").notNull(),channel:text("channel").$type<ReleaseInput["channel"]>().notNull(),title:jsonb("title").$type<ReleaseInput["title"]>().notNull(),notes:jsonb("notes").$type<ReleaseInput["notes"]>().notNull(),...contentDates()},t=>[uniqueIndex("release_version_channel_unique").on(t.version,t.channel),index("release_public_idx").on(t.status,t.publishedAt)]);
/** What lets Dust ask in the name of an account. The key itself is not here, only its fingerprint. */
export const accessKeys=pgTable("access_keys",{id:text("id").primaryKey(),userId:text("user_id").notNull().references(()=>user.id,{onDelete:"cascade"}),name:text("name").notNull(),hash:text("hash").notNull().unique(),createdAt:timestamp("created_at",{withTimezone:true}).defaultNow().notNull(),lastUsed:text("last_used")},t=>[index("access_keys_user_idx").on(t.userId)]);
/** How each service that answers questions is doing. No question, answer or person is in it. */
export const aiProviders=pgTable("ai_providers",{id:text("id").primaryKey(),keyMark:text("key_mark"),restUntil:timestamp("rest_until",{withTimezone:true}),reason:text("reason"),day:text("day").notNull(),answered:integer("answered").notNull().default(0),failed:integer("failed").notNull().default(0)});
/** The settings of Dust that an account keeps, sealed before they come here. One copy for each account. */
export const settingsCopies=pgTable("settings_copies",{userId:text("user_id").primaryKey().references(()=>user.id,{onDelete:"cascade"}),revision:integer("revision").notNull(),sealed:text("sealed").notNull(),savedAt:timestamp("saved_at",{withTimezone:true}).defaultNow().notNull()});
/** What people think of Dust. Nothing in it says who wrote it. */
export const feedback=pgTable("feedback",{id:text("id").primaryKey(),stars:integer("stars").notNull(),text:text("text"),version:text("version"),language:text("language"),createdAt:timestamp("created_at",{withTimezone:true}).defaultNow().notNull()},t=>[index("feedback_time_idx").on(t.createdAt)]);
export const authSchema={user,session,account,verification,rateLimit};

export const ticketStatus=pgEnum("ticket_status",["open","reviewing","resolved"]);
export const tickets=pgTable("support_tickets",{id:text("id").primaryKey(),kind:text("kind").notNull(),title:text("title").notNull(),description:text("description").notNull(),email:text("email"),os:text("os"),version:text("version"),status:ticketStatus("status").default("open").notNull(),...dates()},t=>[index("tickets_status_idx").on(t.status,t.createdAt)]);
export const supportLimits=pgTable("support_limits",{key:text("key").primaryKey(),window:integer("window").notNull(),count:integer("count").notNull()});

import {date,primaryKey} from "drizzle-orm/pg-core";
export const metricKind=pgEnum("metric_kind",["download_requested","download_completed","install_completed","update_check","update_available","update_completed"]);
export const dailyMetrics=pgTable("daily_metrics",{
 day:date("day",{mode:"string"}).notNull(),
 kind:metricKind("kind").notNull(),
 platform:text("platform").notNull(),
 channel:text("channel").notNull(),
 count:bigint("count",{mode:"number"}).notNull().default(0)
},t=>[primaryKey({columns:[t.day,t.kind,t.platform,t.channel]})]);

import {problemKinds} from "../../lib/problems";
export const problemKind=pgEnum("problem_kind",problemKinds);
// How often something went wrong in Dust itself on one day. No single report, person, computer or address is kept.
export const problemReports=pgTable("problem_reports",{
 day:date("day",{mode:"string"}).notNull(),
 kind:problemKind("kind").notNull(),
 place:text("place").notNull(),
 version:text("version").notNull(),
 engine:text("engine").notNull(),
 windows:text("windows").notNull(),
 memory:integer("memory").notNull(),
 channel:text("channel").notNull(),
 count:bigint("count",{mode:"number"}).notNull().default(0),
 worstMs:integer("worst_ms").notNull().default(0)
},t=>[primaryKey({columns:[t.day,t.kind,t.place,t.version,t.engine,t.windows,t.memory,t.channel]})]);
