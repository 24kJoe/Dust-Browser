//! Files that someone chose for a page. A page can read these and no others.

use std::path::Path;
use std::time::UNIX_EPOCH;

use dust_html::{FileSource, FormFile, NodeId};
use dust_js::{NativeFn, Value};

use super::natives::{NOTHING, node_or, number, text, truth};
use super::script::page;
use super::{Page, Stale};

/// More than this of a file is not read at once.
const MOST: u64 = 1 << 30;

/// Endings of names, and the kinds of files that have them.
const KINDS: &[(&str, &str)] = &[
    ("txt", "text/plain"), ("html", "text/html"), ("htm", "text/html"), ("css", "text/css"), ("csv", "text/csv"), ("md", "text/markdown"), ("ics", "text/calendar"),
    ("js", "text/javascript"), ("mjs", "text/javascript"), ("json", "application/json"), ("xml", "text/xml"), ("pdf", "application/pdf"), ("rtf", "application/rtf"),
    ("png", "image/png"), ("jpg", "image/jpeg"), ("jpeg", "image/jpeg"), ("gif", "image/gif"), ("webp", "image/webp"), ("bmp", "image/bmp"), ("ico", "image/x-icon"),
    ("svg", "image/svg+xml"), ("avif", "image/avif"), ("heic", "image/heic"), ("tif", "image/tiff"), ("tiff", "image/tiff"),
    ("mp3", "audio/mpeg"), ("wav", "audio/wav"), ("ogg", "audio/ogg"), ("m4a", "audio/mp4"), ("flac", "audio/flac"), ("aac", "audio/aac"), ("opus", "audio/ogg"),
    ("mp4", "video/mp4"), ("m4v", "video/mp4"), ("webm", "video/webm"), ("mov", "video/quicktime"), ("avi", "video/x-msvideo"), ("mkv", "video/x-matroska"), ("mpeg", "video/mpeg"),
    ("zip", "application/zip"), ("gz", "application/gzip"), ("7z", "application/x-7z-compressed"), ("rar", "application/vnd.rar"), ("tar", "application/x-tar"), ("epub", "application/epub+zip"),
    ("doc", "application/msword"), ("docx", "application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
    ("xls", "application/vnd.ms-excel"), ("xlsx", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
    ("ppt", "application/vnd.ms-powerpoint"), ("pptx", "application/vnd.openxmlformats-officedocument.presentationml.presentation"),
    ("ttf", "font/ttf"), ("otf", "font/otf"), ("woff", "font/woff"), ("woff2", "font/woff2"), ("wasm", "application/wasm"),
];

/// What a page wants to have chosen.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Wish {
    pub several: bool,
    /// Endings of names, without the dot. Empty if everything is fine.
    pub endings: Vec<String>,
}

/// Reads an `accept` such as `.png, image/*`.
fn endings(accept: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for one in accept.split(',').map(|a| a.trim().to_ascii_lowercase()).filter(|a| !a.is_empty()) {
        let found: Vec<String> = match one.strip_prefix('.') {
            // This goes into a pattern of the window that Windows opens.
            Some(ending) if ending.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | '+')) => vec![ending.into()],
            Some(_) => Vec::new(),
            None => {
                let fits = |kind: &str| one.strip_suffix('*').map_or(kind == one, |group| kind.starts_with(group));
                KINDS.iter().filter(|(_, kind)| fits(kind)).map(|(ending, _)| ending.to_string()).collect()
            }
        };
        if found.is_empty() {
            // Better to offer everything than to hide what is wanted.
            return Vec::new();
        }
        out.extend(found);
    }
    out.dedup();
    out
}

fn describe(path: &Path, id: u64) -> Option<FormFile> {
    let about = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    let modified = about.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0.0, |d| d.as_millis() as f64);
    let ending = path.extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase());
    let kind = KINDS.iter().find(|k| k.0 == ending).map_or("", |k| k.1);
    Some(FormFile { id, name: path.file_name()?.to_string_lossy().into_owned(), content_type: kind.into(), size: about.len(), modified, source: FileSource::Disk(path.into()) })
}

impl Page {
    pub fn wish(&self, node: NodeId) -> Wish {
        Wish { several: self.doc.attr(node, "multiple").is_some(), endings: endings(self.doc.attr(node, "accept").unwrap_or("")) }
    }

    /// Someone chose files for a field, or changed their mind.
    pub fn put_files(&mut self, node: NodeId, paths: &[&Path]) {
        let most = if self.wish(node).several { usize::MAX } else { 1 };
        let files: Vec<FormFile> = paths.iter().take(most).filter_map(|p| describe(p, super::frames::new_id())).collect();
        if files.is_empty() {
            if self.vm.is_some() {
                self.hook("unchosen", &[Value::Num(node.0 as f64)]);
            }
            return;
        }
        self.disk.extend(files.iter().map(|f| (f.id, f.clone())));
        self.set_files(node, files);
        self.tell_choice(node);
    }

    fn set_files(&mut self, node: NodeId, files: Vec<FormFile>) {
        self.doc.set_files(node, files);
        (self.restyle, self.stale) = (true, Stale::Layout);
    }
}

pub(super) const FILES: &[(&str, usize, NativeFn)] = &[
    // The files in a field, five things about each.
    ("files", 1, |vm, a| {
        let n = node_or!(vm, a, 0, NOTHING);
        let files = page(vm).doc.files(n).to_vec();
        let mut out = Vec::new();
        for f in files {
            out.extend([Value::Num(f.id as f64), f.name.into(), f.content_type.into(), Value::Num(f.size as f64), Value::Num(f.modified)]);
        }
        Ok(vm.array(out).into())
    }),
    // Part of a file that was chosen; nothing if it can't be read, or is another by now.
    ("readFile", 3, |vm, a| {
        let (id, from, to) = (number(vm, a, 0)? as u64, number(vm, a, 1)? as u64, number(vm, a, 2)? as u64);
        let bytes = page(vm).disk.get(&id).filter(|_| to.saturating_sub(from) <= MOST).and_then(|f| f.read(from, to).ok());
        Ok(bytes.map_or(Value::Null, |b| vm.bytes_array(b).into()))
    }),
    // Puts files of a script into a field: the number of one that was chosen or -1, then bytes,
    // name, kind and time.
    ("putFile", 7, |vm, a| {
        let (n, first) = (node_or!(vm, a, 0, NOTHING), truth(vm, a, 1));
        let (id, data) = (number(vm, a, 2)?, a.get(vm, 3));
        let bytes = vm.bytes_of(&data).map(<[u8]>::to_vec);
        let (name, kind, modified) = (text(vm, a, 4)?, text(vm, a, 5)?, number(vm, a, 6)?);
        let p = page(vm);
        let known = if id >= 0.0 { p.disk.get(&(id as u64)).cloned() } else { None };
        let file = known.or_else(|| bytes.map(|b| FormFile { id: super::frames::new_id(), name, content_type: kind, size: b.len() as u64, modified, source: FileSource::Memory(b.into()) }));
        let mut files = if first { Vec::new() } else { p.doc.files(n).to_vec() };
        files.extend(file);
        p.set_files(n, files);
        Ok(NOTHING)
    }),
];

#[cfg(test)]
mod tests {
    use std::rc::Rc;
    use std::time::Duration;

    use dust_layout::FixedMeasure;
    use dust_net::Url;

    use super::super::{Action, Ask, Surroundings};
    use super::*;

    fn eval(page: &mut Page, code: &str) -> String {
        let result = page.work(|vm| match vm.run_script(code, "test.js", 1) {
            Ok(v) => vm.to_text(&v).unwrap_or_else(|_| "no text".into()),
            Err(e) => format!("failed: {}", vm.error_text(&e)),
        });
        for _ in 0..20 {
            page.run_timers();
            std::thread::sleep(Duration::from_millis(1));
        }
        result.unwrap()
    }

    #[test]
    fn choosing() {
        let html = "<form id=f method=post enctype=multipart/form-data action=/up><input type=file id=i name=n multiple accept=.txt><input name=z value=1></form><a id=a download='my.txt' href='data:,x'>s</a><a id=b download href=https://other.test/x>s</a><script>1</script>";
        let mut p = Page::with_scripts(html, Url::parse("https://site.test/").unwrap(), Rc::new(FixedMeasure), (400.0, 300.0), 1.0);
        p.start_scripts(Surroundings::default());
        p.update();
        let find = |p: &Page, id: &str| p.doc.descendants(dust_html::Document::ROOT).find(|&n| p.doc.attr(n, "id") == Some(id)).unwrap();
        let node = find(&p, "i");
        assert_eq!(p.wish(node), Wish { several: true, endings: vec!["txt".into()] });
        // Scripts can ask, but only soon after a click.
        assert_eq!(eval(&mut p, "var log = []; for (const t of ['input', 'change', 'cancel']) i.addEventListener(t, () => log.push(t + i.files.length)); i.click(); i.files.length + i.value"), "0");
        assert!(p.follow(false).is_empty());
        eval(&mut p, "i.click()");
        assert!(matches!(p.follow(true)[..], [Ask::Files(_, n)] if n == node));
        p.put_files(node, &[]);

        let folder = std::env::temp_dir().join(format!("dust files {}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (one, two) = (folder.join("one.txt"), folder.join("two.png"));
        std::fs::write(&one, "héllo").unwrap();
        std::fs::write(&two, [0x89, 0, 255]).unwrap();
        p.put_files(node, &[&one, &two]);
        assert!(p.is_stale());
        assert_eq!(eval(&mut p, "log.join() + i.value + (i.files === i.files) + (i.files[0] instanceof File) + [...i.files].map((f) => [f.name, f.type, f.size, f.lastModified > 1e12]).join('|')"), "cancel0,input2,change2C:\\fakepath\\one.txttruetrueone.txt,text/plain,6,true|two.png,image/png,3,true");
        eval(&mut p, "var out = [], keep = i.files; (async () => { out.push(await keep[0].text(), await keep[0].slice(1, 3).text(), await keep[0].slice(-2).text(), new Uint8Array(await keep[1].arrayBuffer()).join()); const r = new FileReader(); r.onload = () => out.push(r.result); r.readAsDataURL(keep[1]) })()");
        assert_eq!(eval(&mut p, "out.join('|')"), "héllo|é|lo|137,0,255|data:image/png;base64,iQD/");
        assert_eq!(eval(&mut p, "const d = new FormData(f); [d.getAll('n').map((f) => f.name).join('+'), d.getAll('n')[0] === i.files[0], [...d.keys()]].join()"), "one.txt+two.png,true,n,n,z");

        // What the form sends has the bytes in it.
        let form = find(&p, "f");
        let Action::Go(visit) = p.submit(form, None) else { panic!() };
        let body = String::from_utf8_lossy(&visit.post.unwrap().1).into_owned();
        assert!(body.contains("filename=\"one.txt\"\r\nContent-Type: text/plain\r\n\r\nhéllo\r\n") && body.contains("two.png"), "{body}");

        // An emptied field keeps nothing, but the script still has the files.
        assert_eq!(eval(&mut p, "i.value = ''; i.value = 'x'; [i.files.length, i.value, keep.length].join()"), "0,,2");
        // Scripts can put files of their own there.
        eval(&mut p, "const t = new DataTransfer(); t.items.add(new File(['own'], 'own.txt', { type: 'text/plain' })); t.items.add(keep[0]); i.files = t.files; out = [i.files.length, i.files[0].name, i.files[1] === keep[0], t.types]");
        assert_eq!(eval(&mut p, "out.join()"), "2,own.txt,true,Files");
        let Action::Go(visit) = p.submit(form, None) else { panic!() };
        let body = String::from_utf8_lossy(&visit.post.unwrap().1).into_owned();
        assert!(body.contains("\r\n\r\nown\r\n") && body.contains("héllo"), "{body}");

        // A file that has changed is not what was chosen.
        std::fs::write(&one, "something else").unwrap();
        eval(&mut p, "keep[0].text().then(() => { out = 'read' }, (e) => { out = e.name })");
        assert_eq!(eval(&mut p, "out"), "NotReadableError");
        assert_eq!(p.submit(form, None), Action::Refused);
        std::fs::remove_dir_all(&folder).unwrap();

        // Links that save, and one to a place that decides for itself.
        let (a, b) = (find(&p, "a"), find(&p, "b"));
        assert!(matches!(p.activate(a), Action::Go(v) if v.save.as_deref() == Some("my.txt")));
        assert!(matches!(p.activate(b), Action::Go(v) if v.save.is_none()));
        eval(&mut p, "a.click()");
        assert!(matches!(&p.follow(false)[..], [Ask::Away { visit, elsewhere: false, .. }] if visit.save.is_some()));
    }

    #[test]
    fn what_is_accepted() {
        assert_eq!(endings(".PNG, image/jpeg"), ["png", "jpg", "jpeg"]);
        assert!(endings("audio/*").contains(&"mp3".to_string()) && !endings("audio/*").contains(&"mp4".to_string()));
        for all in ["", "*/*", ".png, application/x-unheard-of", ".a;*.exe"] {
            assert!(endings(all).is_empty(), "{all}");
        }
    }
}
