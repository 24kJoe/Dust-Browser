CREATE TYPE "public"."metric_kind" AS ENUM('download_requested', 'download_completed', 'install_completed', 'update_check', 'update_available', 'update_completed');--> statement-breakpoint
CREATE TABLE "daily_metrics" (
	"day" date NOT NULL,
	"kind" "metric_kind" NOT NULL,
	"platform" text NOT NULL,
	"channel" text NOT NULL,
	"count" bigint DEFAULT 0 NOT NULL,
	CONSTRAINT "daily_metrics_day_kind_platform_channel_pk" PRIMARY KEY("day","kind","platform","channel")
);
