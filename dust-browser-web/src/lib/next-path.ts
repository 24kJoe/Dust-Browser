/** Where to go after signing in. Only a page of this website: "//other.example" and the like would lead away. */
export function nextPath(value:string|null|undefined,otherwise="/account"){
 if(!value||value.length>200||!/^\/[A-Za-z0-9/_-]*$/.test(value)||value.startsWith("//")||/^\/(?:api|(?:ar\/|es\/)?(?:sign-in|reset-password))(?:\/|$)/.test(value))return otherwise;
 return value;
}
