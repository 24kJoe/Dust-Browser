//! Plays films on pages, the way scripts and people do.

use dust_render::DirectWrite;

use super::super::{Loaded, Surroundings};
use super::*;

const FILE: &[u8] = include_bytes!("../../../dust-media/tests/files/clip.mp4");
const PIECES: &[u8] = include_bytes!("../../../dust-media/tests/files/pieces.mp4");

struct Test {
    page: Page,
    asked: usize,
}

const NOTES: &str = "<script>
    const seen = [], names = 'loadstart durationchange loadedmetadata loadeddata canplay canplaythrough play playing pause seeking seeked ended error emptied waiting volumechange ratechange'.split(' ');
    const note = (e) => names.forEach((n) => e.addEventListener(n, () => seen.push(n)));
    let result = '';
    const tell = (p) => p.then(() => { result = 'yes' }, (e) => { result = e.name });
</script>";

fn open(html: &str) -> Test {
    let html = format!("<!DOCTYPE html><style>* {{ margin: 0 }} video {{ display: block }}</style><body>{NOTES}{html}");
    let mut page = Page::with_scripts(&html, Url::parse("https://site.test/dir/").unwrap(), Rc::new(DirectWrite::new().unwrap()), (400.0, 300.0), 1.0);
    page.start_scripts(Surroundings::default());
    page.update();
    Test { page, asked: 0 }
}

impl Test {
    fn turn(&mut self) {
        self.page.run_timers();
        self.page.advance();
        for wanted in self.page.take_wanted() {
            let request = wanted.request(&self.page.url);
            let name = request.url.to_string();
            let file = if name.ends_with("pieces.mp4") { PIECES } else { FILE };
            let range = request.headers.iter().find(|(n, _)| n == "Range").and_then(|(_, v)| v.strip_prefix("bytes=")?.split_once('-')).map(|(a, b)| (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap()));
            self.asked += 1;
            let mut response = Response { url: request.url, status: 200, content_type: "video/mp4".into(), headers: Vec::new(), body: file.to_vec() };
            if name.contains("missing") {
                response.status = 404;
            } else if let Some((from, to)) = range.filter(|_| !name.contains("whole")) {
                response.status = 206;
                response.body = file[from..(to + 1).min(file.len())].to_vec();
                response.headers.push(("content-range".into(), format!("bytes {from}-{to}/{}", file.len())));
            }
            let loaded: Loaded = wanted.finish(Ok(response));
            self.page.receive(loaded);
        }
        if self.page.is_stale() {
            self.page.update();
        }
    }

    fn eval(&mut self, code: &str) -> String {
        let result = self.page.work(|vm| match vm.run_script(code, "test.js", 1) {
            Ok(v) => vm.to_text(&v).unwrap_or_else(|_| "no text".into()),
            Err(e) => format!("failed: {}", vm.error_text(&e)),
        });
        result.unwrap_or_default()
    }

    #[track_caller]
    fn is(&mut self, code: &str, wanted: &str) {
        assert_eq!(self.eval(code), wanted, "{code}");
    }

    #[track_caller]
    fn until(&mut self, code: &str) {
        let begun = Instant::now();
        while self.eval(code) != "true" {
            assert!(begun.elapsed() < Duration::from_secs(8), "{code}: {} {}", self.eval("seen.join()"), self.eval("result"));
            self.turn();
            std::thread::sleep(Duration::from_millis(3));
        }
    }

    fn click(&mut self, x: f32, y: f32) {
        let node = self.page.list().hit(x, y, (0.0, 0.0)).and_then(|h| h.node).unwrap();
        let v = [x as f64, y as f64, 0.0, 0.0, 1.0].map(Value::Num).to_vec();
        let m = self.page.work(|vm| Value::from(vm.array(v))).unwrap();
        self.page.hook("click", &[Value::Num(node.0 as f64), m, false.into()]);
    }
}

#[test]
fn a_video_plays() {
    let mut t = open("<video id=v src=clip.mp4 muted></video><script>note(v)</script>");
    t.until("v.readyState === 4");
    t.is("seen.join()", "loadstart,durationchange,loadedmetadata,loadeddata,canplay,canplaythrough");
    t.is("[v.videoWidth, v.videoHeight, Math.round(v.duration), v.paused, v.currentTime, v.offsetWidth, v.offsetHeight].join()", "160,120,2,true,0,160,120");
    t.is("[v.currentSrc, v.seekable.end(0) === v.duration, v.buffered.length > 0, v.error].join()", "https://site.test/dir/clip.mp4,true,true,");
    assert!(t.page.image(&format!("video:{}", t.page.doc.everything(dust_html::Document::ROOT).find(|&n| t.page.doc.name(n) == "video").unwrap().0)).is_some());
    t.eval("seen.length = 0; tell(v.play())");
    t.until("v.ended");
    t.is("result", "yes");
    t.is("seen.filter((n) => n !== 'waiting').join()", "play,playing,pause,ended");
    t.is("[v.paused, v.currentTime === v.duration, v.played.length, v.played.end(0) > 1.9, v.getVideoPlaybackQuality().totalVideoFrames > 40].join()", "true,true,1,true,true");
    // Again from the start
    t.eval("tell(v.play())");
    t.until("!v.ended && !v.seeking && v.currentTime > 0.1 && v.currentTime < 1.5");
}

#[test]
fn seeking_and_pictures_for_canvases() {
    let mut t = open("<video id=v src=whole.mp4></video><canvas id=c width=16 height=12></canvas><script>note(v);
        const x = c.getContext('2d'), color = () => { x.drawImage(v, 0, 0, 16, 12); const d = x.getImageData(2, 10, 1, 1).data; return d[0] > 200 ? 'red' : d[2] > 200 ? 'blue' : 'other'; };</script>");
    t.eval("v.currentTime = 1.5");
    t.until("seen.includes('seeked') && v.readyState > 1");
    t.is("v.currentTime + color()", "1.5blue");
    t.eval("v.currentTime = 0.2");
    t.is("v.seeking + '' + v.currentTime", "true0.2");
    t.until("!v.seeking");
    t.is("color()", "red");
    t.eval("let frame = 0; v.muted = true; v.play(); v.requestVideoFrameCallback((now, m) => { frame = m.width })");
    t.until("frame === 160");
    t.is("(() => { try { v.currentTime = NaN } catch (e) { return e.name } })()", "TypeError");
}

#[test]
fn choosing_what_to_play() {
    let mut t = open("<video id=v><source src=a.webm type='video/webm'><source src=missing.mp4><source src=clip.mp4 type=video/mp4></video>
        <video id=w src=missing.mp4></video><video id=n preload=none src=clip.mp4></video><audio id=a src=clip.mp4></audio><video id=e></video><script>note(w)</script>");
    t.until("v.readyState === 4 && w.error !== null");
    t.is("[v.currentSrc, w.error.code, w.networkState, n.readyState, e.networkState, a.offsetWidth].join()", "https://site.test/dir/clip.mp4,4,3,0,0,0");
    t.eval("tell(w.play())");
    t.until("result === 'NotSupportedError'");
    // Made by a script, and never on the page
    t.eval("result = ''; const s = document.createElement('video'); s.muted = true; s.src = 'clip.mp4'; tell(s.play())");
    t.until("result === 'yes' && s.currentTime > 0");
    t.eval("s.src = 'missing.mp4'");
    t.until("s.error !== null && s.paused");
    t.is("[v.canPlayType('video/mp4'), v.canPlayType('video/webm'), MediaSource.isTypeSupported('video/mp4; codecs=\"avc1.4d401f\"; width=9999')].join()", "maybe,,false");
}

#[test]
fn nobody_is_startled() {
    let mut t = open("<video id=v src=clip.mp4 autoplay></video><video id=m src=clip.mp4 autoplay muted loop></video>");
    t.until("v.readyState === 4 && m.currentTime > 0.1");
    t.is("v.paused", "true");
    t.eval("tell(v.play())");
    t.until("result === 'NotAllowedError'");
    // Sound comes on without anyone having asked for it.
    t.eval("m.muted = false");
    t.is("m.paused", "true");
}

#[test]
fn controls() {
    let mut t = open("<video id=v src=clip.mp4 controls width=300 height=200></video>");
    t.until("v.readyState === 4");
    let shown = |t: &Test| t.page.list().commands.iter().any(|c| format!("{c:?}").contains(CONTROLS));
    t.page.update();
    assert!(shown(&t));
    t.click(20.0, 180.0);
    t.is("[v.paused, navigator.userActivation.hasBeenActive].join()", "false,true");
    t.until("v.currentTime > 0.1");
    t.turn();
    assert!(!shown(&t));
    t.page.hover(Some((50.0, 50.0)));
    t.page.update();
    assert!(shown(&t));
    t.click(285.0, 180.0);
    t.is("v.muted", "true");
    t.click(193.0, 180.0);
    t.is("v.currentTime.toFixed(1)", "1.0");
    t.click(100.0, 60.0);
    t.is("v.paused", "true");
    let key = format!("{CONTROLS}1:300:200:0:1:61:3700");
    assert!(draw_controls(&key).is_some() && draw_controls("controls:1:2").is_none());
}

#[test]
fn a_page_puts_a_film_together() {
    let mut t = open("<video id=v muted></video><script>note(v);
        const type = 'video/mp4; codecs=\"avc1.42E01E, mp4a.40.2\"', s = new MediaSource(), log = [];
        let b, bytes;
        for (const n of ['sourceopen', 'sourceended', 'sourceclose']) s.addEventListener(n, () => log.push(n));
        v.src = URL.createObjectURL(s);
        s.onsourceopen = async () => {
            s.onsourceopen = null;
            b = s.addSourceBuffer(type);
            for (const n of ['updatestart', 'update', 'updateend', 'error']) b.addEventListener(n, () => log.push(n));
            bytes = new Uint8Array(await (await fetch('pieces.mp4')).arrayBuffer());
            const half = bytes.length >> 1, done = () => new Promise((r) => b.addEventListener('updateend', r, { once: true }));
            b.appendBuffer(bytes.subarray(0, half));
            log.push(b.updating);
            try { b.appendBuffer(bytes) } catch (e) { log.push(e.name) }
            await done();
            b.appendBuffer(bytes.subarray(half));
            await done();
            s.endOfStream();
            log.push(s.readyState);
        };</script>");
    t.until("log.includes('sourceended')");
    t.is("log.join()", "sourceopen,true,InvalidStateError,updatestart,update,updateend,updatestart,update,updateend,ended,sourceended");
    t.is("[s.sourceBuffers.length, s.sourceBuffers[0] === b, b.buffered.length, b.buffered.end(0).toFixed(), s.duration.toFixed(), v.duration.toFixed(), v.videoWidth].join()", "1,true,1,2,2,2,160");
    t.eval("tell(v.play())");
    t.until("v.ended");
    t.eval("b.remove(1, 9)");
    t.until("!b.updating");
    t.is("[s.readyState, b.buffered.end(0) < 1.2].join()", "open,true");
    t.eval("log.length = 0; b.timestampOffset = 10; b.appendBuffer(bytes)");
    t.until("!b.updating");
    t.is("Math.round(b.buffered.start(1)) + ':' + v.buffered.length", "10:2");
    t.eval("v.removeAttribute('src'); v.load()");
    t.until("s.readyState === 'closed' && v.networkState === 0");
    t.is("(() => { try { return b.buffered.length } catch (e) { return e.name } })()", "InvalidStateError");
}
