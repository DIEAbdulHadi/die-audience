//! Sitting in front of a playing screen: one window is watched and the sound of this computer is heard,
//! once and at the speed it plays. The recording is thrown away as soon as the timeline is written.

use crate::media::Result;
use std::path::PathBuf;

pub struct Seat {
    /// Part of the title of the window.
    pub window: String,
    pub seconds: f64,
    /// Left, top, width, height inside the window. None: the whole window.
    pub area: Option<[u32; 4]>,
}

/// A recording that disappears when nobody needs it any more.
pub struct Recording {
    dir: PathBuf,
    pub film: PathBuf,
}

impl Drop for Recording {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// ffmpeg wants a pattern; whatever is not a letter or a number may be anything.
#[cfg(any(windows, test))]
fn pattern(title: &str) -> String {
    title.chars().map(|c| if c.is_alphanumeric() { c } else { '.' }).collect()
}

/// Puts a packet where it belongs in time. Small wobbles in the clock are ignored, real silence stays silence.
#[cfg(any(windows, test))]
fn place(sound: &mut [f32], cursor: &mut usize, at: f64, packet: Option<&[f32]>, frames: usize, rate: f64) {
    let want = (at * rate).round().max(0.0) as usize;
    if want.abs_diff(*cursor) > (rate * 0.03) as usize && (want > *cursor || *cursor == 0) {
        *cursor = want;
    }
    if let Some(p) = packet {
        let from = (*cursor * 2).min(sound.len());
        let n = p.len().min(sound.len() - from);
        sound[from..from + n].copy_from_slice(&p[..n]);
    }
    *cursor += frames;
}

#[cfg(not(windows))]
pub fn watch(_: &Seat) -> Result<Recording> {
    Err("--live works on Windows only for now. Record the screen with another program and give the file to audience.".into())
}

#[cfg(windows)]
pub fn watch(seat: &Seat) -> Result<Recording> {
    use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
    /// Opening the window and the sound takes a moment; it is cut away afterwards.
    const WARM: f64 = 2.5;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?;
    let dir = std::env::temp_dir().join(format!("audience-live-{}-{}", std::process::id(), stamp.as_millis()));
    std::fs::create_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let rec = Recording { film: dir.join("live.mkv"), dir };
    let (seen, heard) = (rec.dir.join("seen.mkv"), rec.dir.join("heard.f32"));
    let all = WARM + seat.seconds;

    let stop = Arc::new(AtomicBool::new(false));
    let start = wasapi::now();
    let zero = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?.as_micros();
    let ears = std::thread::spawn({
        let stop = stop.clone();
        move || wasapi::listen(start, all, &stop)
    });
    let crop = seat.area.map_or(String::new(), |[x, y, w, h]| format!("crop={w}:{h}:{x}:{y},"));
    // The clock on the wall is written on every picture, so that picture and sound share one zero.
    let graph = format!(
        "gfxcapture=window_title='(?i){}':capture_cursor=0:max_framerate=30,hwdownload,format=bgra,{crop}scale=w='trunc(iw*min(1,1280/max(iw,ih))/2)*2':h='trunc(ih*min(1,1280/max(iw,ih))/2)*2':flags=area,setpts='(RTCTIME-{zero})/(1000000*TB)'[v]",
        pattern(&seat.window)
    );
    let mut c = crate::media::tool("ffmpeg");
    c.args(["-y", "-filter_complex", &graph, "-map", "[v]", "-fps_mode", "cfr", "-r", "30", "-t", &format!("{all:.3}")]);
    c.args(["-c:v", "libx264", "-preset", "ultrafast", "-crf", "12", "-g", "1", "-pix_fmt", "yuv420p"]).arg(&seen);
    c.stdin(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let mut eyes = c.spawn().map_err(|e| format!("ffmpeg: {e}"))?;
    eprintln!("watching \"{}\" for {:.0} seconds", seat.window, seat.seconds);
    let begun = Instant::now();
    let ended = loop {
        if let Some(s) = eyes.try_wait().map_err(|e| e.to_string())? {
            break Some(s);
        }
        // A window that stands still gives no new pictures, so ffmpeg may wait for one for ever. A q ends it cleanly.
        if begun.elapsed().as_secs_f64() > all + 2.0 {
            use std::io::Write;
            if let Some(mut i) = eyes.stdin.take() {
                let _ = i.write_all(b"q");
            }
            if begun.elapsed().as_secs_f64() > all + 7.0 {
                let _ = eyes.kill();
                let _ = eyes.wait();
                break None;
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    stop.store(true, Ordering::Relaxed);
    let sound = ears.join().map_err(|_| "the listening stopped by accident".to_string())?;
    if ended.is_some_and(|s| !s.success()) || !seen.is_file() {
        let mut why = String::new();
        if let Some(mut e) = eyes.stderr.take() {
            let _ = std::io::Read::read_to_string(&mut e, &mut why);
        }
        return Err(format!("no window with \"{}\" in its title could be watched. It has to be open, not minimised, and not behind another window.\n{}", seat.window, why.trim()));
    }

    let mut m = crate::media::tool("ffmpeg");
    let cut = format!("{WARM}");
    m.args(["-y", "-ss", &cut, "-i"]).arg(&seen);
    match &sound {
        Ok(s) => {
            let bytes: Vec<u8> = s.iter().flat_map(|v| v.to_le_bytes()).collect();
            std::fs::write(&heard, bytes).map_err(|e| format!("{}: {e}", heard.display()))?;
            m.args(["-f", "f32le", "-ar", "48000", "-ac", "2", "-ss", &cut, "-i"]).arg(&heard).args(["-c:a", "pcm_f32le"]);
        }
        Err(e) => eprintln!("the sound could not be heard: {e}"),
    }
    // A window that stood still at the end gave no more pictures; the last one is held until the time is over.
    let hold = format!("tpad=stop_mode=clone:stop_duration={all:.3}");
    let out = m.args(["-vf", &hold, "-t", &format!("{:.3}", seat.seconds), "-c:v", "libx264", "-preset", "ultrafast", "-crf", "12"]).arg(&rec.film).output().map_err(|e| format!("ffmpeg: {e}"))?;
    if !out.status.success() {
        return Err(format!("picture and sound could not be joined: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(rec)
}

/// The sound that is playing on this computer, straight from Windows (WASAPI loopback).
#[cfg(windows)]
mod wasapi {
    use super::place;
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicBool, Ordering};

    type Com = *mut *const *const c_void;
    #[repr(C)]
    struct Guid(u32, u16, u16, [u8; 8]);
    const ENUMERATOR: Guid = Guid(0xBCDE0395, 0xE52F, 0x467C, [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E]);
    const I_ENUMERATOR: Guid = Guid(0xA95664D2, 0x9614, 0x4F35, [0xA7, 0x46, 0xDE, 0x8D, 0xB6, 0x36, 0x17, 0xE6]);
    const I_CLIENT: Guid = Guid(0x1CB9AD4C, 0xDBFA, 0x4C32, [0xB1, 0x78, 0xC2, 0xF5, 0x68, 0xA7, 0x03, 0xB2]);
    const I_CAPTURE: Guid = Guid(0xC8ADBD64, 0xE71E, 0x48A0, [0xA4, 0xDE, 0x18, 0x5C, 0x39, 0x5C, 0xD3, 0x17]);
    #[repr(C, packed)]
    struct Format { tag: u16, channels: u16, rate: u32, bytes: u32, align: u16, bits: u16, extra: u16 }

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(reserved: *const c_void, how: u32) -> i32;
        fn CoCreateInstance(class: *const Guid, outer: *const c_void, context: u32, id: *const Guid, out: *mut Com) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn QueryPerformanceCounter(v: *mut i64) -> i32;
        fn QueryPerformanceFrequency(v: *mut i64) -> i32;
    }

    /// Seconds on the clock that Windows also writes on every packet of sound.
    pub fn now() -> f64 {
        let (mut c, mut f) = (0, 1);
        // SAFETY: both only write one i64 to a place that is ours.
        unsafe { (QueryPerformanceCounter(&mut c), QueryPerformanceFrequency(&mut f)) };
        c as f64 / f as f64
    }

    /// The method at place `n` in the table of a COM object.
    macro_rules! call {
        ($o:expr, $n:expr, ($($t:ty),*) $(, $a:expr)*) => {{
            let f: unsafe extern "system" fn(Com $(, $t)*) -> i32 = std::mem::transmute(*(*$o).add($n));
            f($o $(, $a)*)
        }};
    }

    /// Gives a COM object back when it is no longer used.
    struct Held(Com);
    impl Drop for Held {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: place 2 of every COM table is Release, and this is the last use.
                unsafe { call!(self.0, 2, ()) };
            }
        }
    }

    fn ok(code: i32, what: &str) -> Result<(), String> {
        if code < 0 { Err(format!("{what} (Windows says {code:#010x})")) } else { Ok(()) }
    }

    pub fn listen(start: f64, seconds: f64, stop: &AtomicBool) -> Result<Vec<f32>, String> {
        const RATE: u32 = 48000;
        let mut sound = vec![0f32; (seconds * RATE as f64) as usize * 2];
        // SAFETY: the places in the tables and the arguments follow mmdeviceapi.h and audioclient.h;
        // every object is checked before use and released by Held; a packet is read only until it is given back.
        unsafe {
            ok(CoInitializeEx(null(), 0), "COM did not start")?;
            let (mut list, mut device, mut client, mut capture) = (Held(null_mut()), Held(null_mut()), Held(null_mut()), Held(null_mut()));
            ok(CoCreateInstance(&ENUMERATOR, null(), 23, &I_ENUMERATOR, &mut list.0), "no list of sound devices")?;
            ok(call!(list.0, 4, (u32, u32, *mut Com), 0, 0, &mut device.0), "no loudspeaker is set")?;
            ok(call!(device.0, 3, (*const Guid, u32, *const c_void, *mut Com), &I_CLIENT, 23, null(), &mut client.0), "the loudspeaker does not open")?;
            let f = Format { tag: 3, channels: 2, rate: RATE, bytes: RATE * 8, align: 8, bits: 32, extra: 0 };
            // Loopback, and let Windows turn whatever plays into 48 kHz stereo.
            ok(call!(client.0, 3, (u32, u32, i64, i64, *const Format, *const c_void), 0, 0x8802_0000, 5_000_000, 0, &f, null()), "the loudspeaker cannot be listened to")?;
            ok(call!(client.0, 14, (*const Guid, *mut Com), &I_CAPTURE, &mut capture.0), "no sound packets")?;
            ok(call!(client.0, 10, ()), "listening did not start")?;
            let mut cursor = 0;
            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(10));
                loop {
                    let mut waiting = 0u32;
                    ok(call!(capture.0, 5, (*mut u32), &mut waiting), "the sound broke off")?;
                    if waiting == 0 {
                        break;
                    }
                    let (mut data, mut frames, mut flags, mut at, mut clock) = (null_mut::<f32>(), 0u32, 0u32, 0u64, 0u64);
                    ok(call!(capture.0, 3, (*mut *mut f32, *mut u32, *mut u32, *mut u64, *mut u64), &mut data, &mut frames, &mut flags, &mut at, &mut clock), "a packet of sound was lost")?;
                    let silent = flags & 2 != 0 || data.is_null();
                    let packet = (!silent).then(|| std::slice::from_raw_parts(data, frames as usize * 2));
                    place(&mut sound, &mut cursor, clock as f64 / 1e7 - start, packet, frames as usize, RATE as f64);
                    ok(call!(capture.0, 4, (u32), frames), "a packet of sound was not given back")?;
                }
            }
            call!(client.0, 11, ());
        }
        Ok(sound)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_with_signs_cannot_break_the_pattern() {
        assert_eq!(pattern("(3) It's: a, [b]"), ".3. It.s. a. .b.".replace(' ', "."));
    }

    #[test]
    fn packets_land_on_their_time_and_gaps_stay_silent() {
        let (mut s, mut c) = (vec![0f32; 2000], 0);
        place(&mut s, &mut c, 0.1, Some(&[1.0; 20]), 10, 1000.0);
        place(&mut s, &mut c, 0.112, Some(&[2.0; 20]), 10, 1000.0); // 2 ms late: a wobble, it follows at once
        place(&mut s, &mut c, 0.5, Some(&[3.0; 20]), 10, 1000.0); // a real gap
        assert_eq!((s[199], s[200], s[220], s[240], s[1000]), (0.0, 1.0, 2.0, 0.0, 3.0));
        place(&mut s, &mut c, 0.995, Some(&[4.0; 40]), 20, 1000.0); // runs over the end without harm
        assert_eq!(s[1999], 4.0);
    }
}
