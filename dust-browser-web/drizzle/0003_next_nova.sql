CREATE TYPE "public"."problem_kind" AS ENUM('stopped', 'no_start', 'engine', 'window', 'page', 'froze', 'slow_start', 'slow_screen', 'script');--> statement-breakpoint
CREATE TABLE "problem_reports" (
	"day" date NOT NULL,
	"kind" "problem_kind" NOT NULL,
	"place" text NOT NULL,
	"version" text NOT NULL,
	"engine" text NOT NULL,
	"windows" text NOT NULL,
	"memory" integer NOT NULL,
	"channel" text NOT NULL,
	"count" bigint DEFAULT 0 NOT NULL,
	"worst_ms" integer DEFAULT 0 NOT NULL,
	CONSTRAINT "problem_reports_day_kind_place_version_engine_windows_memory_channel_pk" PRIMARY KEY("day","kind","place","version","engine","windows","memory","channel")
);
