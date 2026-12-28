//! Draws on canvases, and looks at the pixels as scripts do.

use dust_render::DirectWrite;

use super::super::{Loaded, Wanted};
use super::*;
use crate::page::Surroundings;

fn page(html: &str) -> Page {
    let html = format!("<!DOCTYPE html><style>* {{ margin: 0 }}</style><body>{html}");
    let mut page = Page::with_scripts(&html, Url::parse("https://site.test/dir/").unwrap(), Rc::new(DirectWrite::new().unwrap()), (400.0, 300.0), 1.0);
    page.start_scripts(Surroundings::default());
    page.update();
    page
}

const CANVAS: &str = "<canvas id=c width=60 height=40></canvas><script>
    const x = c.getContext('2d'), at = (px, py) => [...x.getImageData(px, py, 1, 1).data].join();
    const fresh = () => { c.width = 60; };
    const error = (f) => { try { f(); return 'none' } catch (e) { return e.name } };
</script>";

#[track_caller]
fn all(page: &mut Page, list: &[(&str, &str)]) {
    for (code, wanted) in list {
        let result = page.work(|vm| match vm.run_script(code, "test.js", 1) {
            Ok(v) => vm.to_text(&v).unwrap_or_else(|_| "no text".into()),
            Err(e) => format!("failed: {}", vm.error_text(&e)),
        });
        assert_eq!(result.as_deref(), Some(*wanted), "{code}");
    }
}

#[test]
fn shapes() {
    let mut p = page(CANVAS);
    all(&mut p, &[
        ("x.fillStyle = 'red'; x.fillRect(10, 10, 20, 20); [at(9, 9), at(10, 10), at(29, 29), at(30, 30)].join('|')", "0,0,0,0|255,0,0,255|255,0,0,255|0,0,0,0"),
        ("x.clearRect(15, 15, 5, 5); [at(14, 14), at(15, 15)].join('|')", "255,0,0,255|0,0,0,0"),
        ("x.save(); x.translate(40, 0); x.scale(2, 2); x.fillStyle = '#00f'; x.fillRect(0, 0, 5, 5); x.restore(); [at(49, 9), at(50, 9)].join('|')", "0,0,255,255|0,0,0,0"),
        ("x.fillStyle + x.globalAlpha", "#ff00001"),
        // Its state and the path go along with the picture.
        ("x.rect(0, 0, 9, 9); fresh(); x.fill(); [at(12, 12), at(1, 1), x.fillStyle].join('|')", "0,0,0,0|0,0,0,0|#000000"),
        ("x.lineWidth = 4; x.beginPath(); x.moveTo(0, 20); x.lineTo(60, 20); x.stroke(); [at(30, 17), at(30, 18), at(30, 21), at(30, 22)].map((c) => c.split(',')[3]).join()", "0,255,255,0"),
        // The transform is of when a point was added, and the pen is of when it is drawn.
        ("fresh(); x.beginPath(); x.translate(10, 0); x.moveTo(0, 20); x.lineTo(20, 20); x.resetTransform(); x.scale(1, 5); x.lineWidth = 2; x.stroke(); [at(9, 20), at(10, 16), at(10, 24), at(10, 26)].map((c) => c.split(',')[3]).join()", "0,255,255,0"),
        // A closed part goes on from where it began.
        ("fresh(); x.beginPath(); x.moveTo(5, 5); x.lineTo(50, 5); x.lineTo(50, 30); x.closePath(); x.lineTo(5, 35); x.lineWidth = 2; x.stroke(); at(5, 25).split(',')[3]", "255"),
        ("fresh(); x.beginPath(); x.arc(20, 20, 10, 0, 7); x.fill(); [at(20, 11), at(11, 11)].join('|')", "0,0,0,255|0,0,0,0"),
        ("error(() => x.arc(0, 0, -1, 0, 1)) + error(() => x.arc(NaN, 0, -1, 0, 1))", "IndexSizeErrornone"),
        ("x.fillStyle = 'nonsense'; x.lineWidth = -3; x.lineCap = 'x'; x.globalAlpha = 2; [x.fillStyle, x.lineWidth, x.lineCap, x.globalAlpha].join()", "#000000,1,butt,1"),
        ("x.fillStyle = 'rgba(1, 2, 3, .5)'; x.fillStyle", "rgba(1, 2, 3, 0.5)"),
        ("x.setLineDash([1, 2, 3]); x.getLineDash().join()", "1,2,3,1,2,3"),
        ("new Path2D('M0 0h9v9z') instanceof Path2D && c.getContext('webgl') === null && c.getContext('2d') === x", "true"),
        ("x.setLineDash([]); x.beginPath(); x.rect(10, 10, 10, 10); [x.isPointInPath(15, 15), x.isPointInPath(5, 5), x.isPointInStroke(10, 15), x.isPointInStroke(15, 15)].join()", "true,false,true,false"),
    ]);
}

#[test]
fn paint_and_mixing() {
    let mut p = page(CANVAS);
    all(&mut p, &[
        ("let g = x.createLinearGradient(0, 0, 60, 0); g.addColorStop(0, 'red'); g.addColorStop(1, 'blue'); x.fillStyle = g; x.fillRect(0, 0, 60, 40); const [r, , b] = at(30, 5).split(','); Math.abs(r - b) < 12 && r > 100", "true"),
        ("error(() => g.addColorStop(2, 'red')) + error(() => g.addColorStop(0, 'x'))", "IndexSizeErrorSyntaxError"),
        ("g = x.createConicGradient(0, 30, 20); g.addColorStop(0, 'red'); g.addColorStop(.5, 'red'); g.addColorStop(.5, 'blue'); g.addColorStop(1, 'blue'); x.fillStyle = g; x.fillRect(0, 0, 60, 40); [at(30, 35), at(30, 5)].join('|')", "255,0,0,255|0,0,255,255"),
        ("fresh(); x.fillStyle = 'red'; x.fillRect(0, 0, 20, 20); x.globalCompositeOperation = 'destination-over'; x.fillStyle = 'blue'; x.fillRect(10, 0, 20, 20); [at(15, 5), at(25, 5)].join('|')", "255,0,0,255|0,0,255,255"),
        ("x.globalCompositeOperation = 'multiply'; x.fillStyle = '#808080'; x.fillRect(0, 0, 60, 40); [at(5, 5), at(50, 30)].join('|')", "128,0,0,255|128,128,128,255"),
        ("x.globalCompositeOperation = 'destination-in'; x.fillRect(0, 0, 10, 10); [at(5, 5), at(50, 30)].join('|')", "128,0,0,255|0,0,0,0"),
        // Those outside of the clip stay as they are, however it is mixed.
        ("fresh(); x.fillStyle = 'red'; x.fillRect(0, 0, 60, 40); x.save(); x.beginPath(); x.rect(0, 0, 10, 10); x.clip(); x.globalCompositeOperation = 'copy'; x.fillStyle = 'lime'; x.fillRect(0, 0, 5, 5); x.restore(); [at(2, 2), at(7, 7), at(20, 20)].join('|')", "0,255,0,255|0,0,0,0|255,0,0,255"),
        ("x.fillStyle = 'blue'; x.fillRect(20, 20, 1, 1); at(20, 20)", "0,0,255,255"),
        ("fresh(); x.shadowColor = 'red'; x.shadowOffsetX = 20; x.fillRect(5, 5, 10, 10); [at(10, 10), at(30, 10), at(40, 10)].join('|')", "0,0,0,255|255,0,0,255|0,0,0,0"),
        ("fresh(); x.shadowColor = 'red'; x.shadowBlur = 10; x.fillRect(20, 10, 20, 20); const n = +at(17, 20).split(',')[3], f = +at(8, 20).split(',')[3]; n > 40 && n < 128 && f < 5", "true"),
    ]);
}

#[test]
fn pictures_and_pixels() {
    let mut p = page(CANVAS);
    all(&mut p, &[
        ("const o = new OffscreenCanvas(4, 4), y = o.getContext('2d'); y.fillStyle = 'red'; y.fillRect(0, 0, 2, 4); y.fillStyle = 'blue'; y.fillRect(2, 0, 2, 4); x.imageSmoothingEnabled = false; x.drawImage(o, 0, 0, 40, 40); [at(19, 5), at(20, 5), at(40, 5)].join('|')", "255,0,0,255|0,0,255,255|0,0,0,0"),
        // Half of the part is beyond the picture.
        ("fresh(); x.drawImage(o, 2, 0, 4, 4, 0, 0, 40, 40); [at(10, 5), at(25, 5)].join('|')", "0,0,255,255|0,0,0,0"),
        ("fresh(); x.fillStyle = x.createPattern(o, 'repeat-x'); y.clearRect(0, 0, 9, 9); x.fillRect(0, 0, 60, 40); [at(4, 1), at(6, 1), at(4, 20)].join('|')", "255,0,0,255|0,0,255,255|0,0,0,0"),
        ("const d = x.createImageData(2, 1); d.data.set([1, 2, 3, 255, 200, 100, 50, 128]); fresh(); x.putImageData(d, 5, 5); [at(5, 5), at(4, 5)].join('|')", "1,2,3,255|0,0,0,0"),
        ("Math.abs(at(6, 5).split(',')[0] - 200) < 3", "true"),
        ("x.getImageData(-1, -1, 2, 2).data.length + ' ' + error(() => x.getImageData(0, 0, 0, 1)) + error(() => new ImageData(0, 1))", "16 IndexSizeErrorIndexSizeError"),
        ("c.toDataURL().slice(0, 32) + c.toDataURL('image/jpeg').slice(0, 27)", "data:image/png;base64,iVBORw0KGgdata:image/jpeg;base64,/9j/"),
        ("const empty = document.createElement('canvas'); empty.width = 0; [empty.toDataURL(), error(() => x.drawImage(empty, 0, 0)), empty.width, empty.height].join()", "data:,,InvalidStateError,0,150"),
    ]);
}

#[test]
fn words() {
    let mut p = page(CANVAS);
    all(&mut p, &[
        ("x.font = 'italic bold 1.5em/2 Arial, sans-serif'; x.font", "italic bold 15px Arial, sans-serif"),
        ("x.font = 'nonsense'; x.font = '20px Arial'; x.font", "20px Arial"),
        ("const m = x.measureText('HH'), w = m.width; w > 28 && w < 30 && m.actualBoundingBoxAscent > 13 && m.actualBoundingBoxAscent < 16 && Math.abs(m.actualBoundingBoxDescent) < 1.5", "true"),
        ("const ink = () => { const d = x.getImageData(0, 0, 60, 40).data; let l = 99, t = 99, b = -1; for (let i = 3; i < d.length; i += 4) if (d[i] > 100) { const p = i >> 2; l = Math.min(l, p % 60); t = Math.min(t, p / 60 | 0); b = Math.max(b, p / 60 | 0); } return [l, t, b]; }; x.fillText('HH', 10, 30); const [l, t, b] = ink(); l >= 10 && l < 13 && t > 13 && t < 18 && b === 29", "true"),
        ("fresh(); x.font = '20px Arial'; x.textBaseline = 'top'; x.textAlign = 'right'; x.fillText('HH', 60, 0); const i = ink(); i[0] > 30 && i[0] < 34 && i[1] < 8", "true"),
        ("fresh(); x.font = '40px Arial'; x.strokeText('H', 5, 35); const u = ink(); u[0] < 12 && +at(14, 20).split(',')[3] < 128", "true"),
    ]);
}

#[test]
fn pictures_of_others_can_not_be_read() {
    let mut p = page(&format!("{CANVAS}<img id=i src=https://other.test/a.png><img id=j crossorigin src=https://other.test/a.png><img id=k src=in.png>"));
    let wanted = p.take_wanted();
    assert!(wanted.iter().any(|w| matches!(w, Wanted::OpenImage(_)) && w.request(&p.url).script));
    let image = || Some(Image { width: 2, height: 2, pixels: vec![255; 16] });
    p.receive(Loaded::Image("https://other.test/a.png".into(), image()));
    p.receive(Loaded::Image("open:https://other.test/a.png".into(), image()));
    // It was sent on to somebody else.
    p.receive(Loaded::Strayed(Box::new(Loaded::Image("https://site.test/dir/in.png".into(), image()))));
    p.update();
    all(&mut p, &[
        ("i.currentSrc + j.currentSrc", "https://other.test/a.pnghttps://other.test/a.png"),
        ("x.drawImage(j, 0, 0); at(0, 0)", "255,255,255,255"),
        ("x.drawImage(i, 0, 0); [error(() => at(0, 0)), error(() => c.toDataURL()), error(() => c.toBlob(() => 0))].join()", "SecurityError,SecurityError,SecurityError"),
        // It goes on to whatever that is drawn on.
        ("const z = new OffscreenCanvas(5, 5).getContext('2d'); z.drawImage(c, 0, 0); error(() => z.getImageData(0, 0, 1, 1))", "SecurityError"),
        ("fresh(); at(0, 0)", "0,0,0,0"),
        ("x.fillStyle = x.createPattern(i, 'repeat'); x.fillRect(0, 0, 9, 9); error(() => at(0, 0))", "SecurityError"),
        ("fresh(); x.drawImage(k, 0, 0); error(() => at(0, 0))", "SecurityError"),
    ]);
}

#[test]
fn canvases_are_seen_on_the_page() {
    let mut p = page(&format!("{CANVAS}<canvas id=wide width=100 height=50 style='width: 200px; display: block'></canvas><canvas id=usual></canvas>"));
    all(&mut p, &[
        ("[wide, usual].map((e) => { const r = e.getBoundingClientRect(); return [r.width, r.height]; }).join('|')", "200,100|300,150"),
        ("x.fillRect(0, 0, 60, 40)", "undefined"),
    ]);
    assert!(p.is_stale());
    p.update();
    let node = p.doc.by_id("c").unwrap();
    let Some(Graphic::Pixels(image)) = p.image(&format!("canvas:{}", node.0)) else { panic!("there is no picture") };
    assert_eq!((image.width, image.height, &image.pixels[..4]), (60, 40, &[0, 0, 0, 255][..]));
    assert!(!p.is_stale());
}

#[test]
fn matrices() {
    let mut p = page("<script>0</script>");
    all(&mut p, &[
        ("new DOMMatrix().translate(5, 6).scale(2).toString()", "matrix(2, 0, 0, 2, 5, 6)"),
        ("new DOMMatrix([2, 0, 0, 4, 6, 8]).inverse().toString()", "matrix(0.5, 0, 0, 0.25, -3, -2)"),
        ("const m = new DOMMatrix('matrix(1, 2, 3, 4, 5, 6)'); m.e = 9; [m.a, m.m41, m.is2D, m.isIdentity].join()", "1,9,true,false"),
        ("new DOMPoint(1, 0).matrixTransform(new DOMMatrix().rotate(90)).y", "1"),
        ("new DOMMatrix().rotate(0, 90).is2D", "false"),
    ]);
}
