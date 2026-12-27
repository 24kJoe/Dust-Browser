export const problemKinds=["stopped","no_start","engine","window","page","froze","slow_start","slow_screen","script"] as const;
export type ProblemKind=typeof problemKinds[number];
export type ProblemGroup={kind:ProblemKind;place:string;count:number;worstMs:number;lastDay:string;versions:string[];engines:string[];windows:string[];memory:number[]};
export type ProblemReport={days:number;firstDay:string;lastDay:string;total:number;versions:string[];groups:ProblemGroup[]};
