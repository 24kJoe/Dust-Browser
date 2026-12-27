export const metricKinds=["download_requested","download_completed","install_completed","update_check","update_available","update_completed"] as const;
export type MetricKind=typeof metricKinds[number];
export const metricPlatforms=["windows","macos","linux","unknown"] as const;
export type MetricPlatform=typeof metricPlatforms[number];
export const metricChannels=["stable","beta","nightly","unknown"] as const;
export type MetricChannel=typeof metricChannels[number];
export type MetricCounts=Record<MetricKind,number>;
export type MetricReport={days:number;firstDay:string;lastDay:string;totals:MetricCounts;previous:MetricCounts;series:{day:string;counts:MetricCounts}[];platforms:{platform:MetricPlatform;counts:MetricCounts}[];channels:{channel:MetricChannel;counts:MetricCounts}[];updatesConfigured:boolean;retentionDays:number};
export function emptyCounts():MetricCounts{return Object.fromEntries(metricKinds.map(k=>[k,0])) as MetricCounts}
export function metricDay(offset=0,now=new Date()){const date=new Date(now);date.setUTCDate(date.getUTCDate()+offset);return date.toISOString().slice(0,10)}
export function metricPlatform(value:unknown):MetricPlatform{return metricPlatforms.includes(value as MetricPlatform)?value as MetricPlatform:"unknown"}
export function metricChannel(value:unknown):MetricChannel{return metricChannels.includes(value as MetricChannel)?value as MetricChannel:"unknown"}
