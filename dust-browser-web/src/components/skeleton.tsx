export function Skeleton({label="Loading"}:{label?:string}) {
 return <span className="skeleton-layout" role="status" aria-label={label} aria-busy="true">{[0,1,2].map(i=><span key={i} className="skeleton-block" aria-hidden="true"/>)}</span>;
}
