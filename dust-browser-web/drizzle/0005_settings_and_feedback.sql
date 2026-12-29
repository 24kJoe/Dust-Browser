CREATE TABLE "feedback" (
	"id" text PRIMARY KEY NOT NULL,
	"stars" integer NOT NULL,
	"text" text,
	"version" text,
	"language" text,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL
);
--> statement-breakpoint
CREATE TABLE "settings_copies" (
	"user_id" text PRIMARY KEY NOT NULL,
	"revision" integer NOT NULL,
	"sealed" text NOT NULL,
	"saved_at" timestamp with time zone DEFAULT now() NOT NULL
);
--> statement-breakpoint
ALTER TABLE "settings_copies" ADD CONSTRAINT "settings_copies_user_id_user_id_fk" FOREIGN KEY ("user_id") REFERENCES "public"."user"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
CREATE INDEX "feedback_time_idx" ON "feedback" USING btree ("created_at");