/** Pictures that were uploaded here. Visitors get them from this website, which asks Cloudinary for them. */
export const pictureFolders=["covers","people"] as const;
export type PictureFolder=typeof pictureFolders[number];
const FORM=/^\/media\/(covers|people)\/[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}\.webp$/;
export const ownPicture=(path:string|null|undefined):path is string=>!!path&&FORM.test(path);
