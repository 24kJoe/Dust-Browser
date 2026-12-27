export function validArticleSlug(slug:unknown):slug is string{return typeof slug==="string"&&slug.length>=3&&slug.length<=100&&slug!=="article"&&/^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(slug)}
export function articlePath(slug:string){return "/blog/"+encodeURIComponent(slug)}
export function articleSlugFromPath(path:string){const match=path.match(/^\/blog\/([^/]+)\/?$/);return match&&validArticleSlug(match[1])?match[1]:null}
