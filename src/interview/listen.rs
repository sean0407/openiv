//! What the Mac plays (the other side of a call), apart from any recording:
//! a capture of its own, that runs only while an interview does. OpenWhy's own
//! sounds are left out.

use std::sync::Mutex;
use std::sync::mpsc::{SyncSender, TrySendError};

use anyhow::{Context, Result, anyhow};
use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_foundation::{NSArray, NSError, NSObject, NSObjectProtocol, NSString};
use objc2_screen_capture_kit::*;

use crate::mixer::Resampler;
use crate::screen::wait_err;

/// Samples a second, in mono.
pub const RATE: f64 = 48000.0;

/// What a source of sound hands over.
pub enum Sound {
    Samples(Vec<f32>),
    /// The person ended it in macOS's own menu.
    Stopped(String),
    /// From the microphone.
    Mine(Vec<f32>),
    /// It stopped by itself; why.
    Lost(String),
    /// The file is over.
    End,
}

pub struct Ivars {
    to: Mutex<SyncSender<Sound>>,
    /// The microphone may come at another rate.
    mic: Mutex<Option<Resampler>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "OpenWhySystemSound"]
    #[ivars = Ivars]
    struct Output;

    unsafe impl NSObjectProtocol for Output {}

    unsafe impl SCStreamOutput for Output {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        unsafe fn did_output(&self, _stream: &SCStream, sb: &CMSampleBuffer, kind: SCStreamOutputType) {
            // The picture (2 x 2 pixels) is thrown away.
            if kind == SCStreamOutputType::Screen || !unsafe { sb.is_valid() } {
                return;
            }
            let Some((pts, rate, frames)) = crate::mixer::decode(sb) else { return };
            if kind == SCStreamOutputType::Microphone {
                let mut mic = self.ivars().mic.lock().unwrap();
                let frames = if rate == RATE { frames } else { mic.get_or_insert_with(|| Resampler::new(rate, RATE, pts)).push(pts, rate, frames).1 };
                self.send(Sound::Mine(frames.iter().map(|f| (f[0] + f[1]) / 2.0).collect()));
                return;
            }
            if rate != RATE {
                self.send(Sound::Lost(format!("system audio came at {rate} Hz")));
                return;
            }
            self.send(Sound::Samples(frames.iter().map(|f| (f[0] + f[1]) / 2.0).collect()));
        }
    }

    unsafe impl SCStreamDelegate for Output {
        #[unsafe(method(stream:didStopWithError:))]
        unsafe fn did_stop(&self, _stream: &SCStream, error: &NSError) {
            let why = error.localizedDescription().to_string();
            // SCStreamErrorUserStopped
            self.send(if error.code() == -3817 { Sound::Stopped(why) } else { Sound::Lost(why) });
        }
    }
);

impl Output {
    fn send(&self, s: Sound) {
        // Never wait on the capture's queue; the receiver holds many seconds.
        if let Err(TrySendError::Full(Sound::Samples(_) | Sound::Mine(_))) = self.ivars().to.lock().unwrap().try_send(s) {
            eprintln!("rec: interview: sound dropped, the transcriber is behind");
        }
    }
}

pub struct SystemSound {
    stream: Retained<SCStream>,
    _output: Retained<Output>,
    _queue: DispatchRetained<DispatchQueue>,
}

impl SystemSound {
    /// `mic`: the microphone too, by its ID; None in it for the Mac's own choice.
    pub fn start(to: SyncSender<Sound>, mic: Option<Option<String>>) -> Result<SystemSound> {
        SystemSound::with(to, mic, true)
    }

    /// Only the microphone.
    pub fn microphone(to: SyncSender<Sound>, mic: Option<String>) -> Result<SystemSound> {
        SystemSound::with(to, Some(mic), false)
    }

    fn with(to: SyncSender<Sound>, mic: Option<Option<String>>, mac: bool) -> Result<SystemSound> {
        let displays = crate::screen::displays()?;
        let display = &displays.first().context("no display is connected")?.display;
        // SAFETY: plain ScreenCaptureKit calls; `output` and the queue live as
        // long as the stream.
        unsafe {
            let filter = SCContentFilter::initWithDisplay_excludingWindows(SCContentFilter::alloc(), display, &NSArray::new());
            let conf = SCStreamConfiguration::new();
            // There is no capture without a picture: as little as possible.
            conf.setWidth(2);
            conf.setHeight(2);
            conf.setMinimumFrameInterval(CMTime::new(1, 1));
            conf.setShowsCursor(false);
            conf.setCapturesAudio(mac);
            conf.setSampleRate(RATE as isize);
            conf.setChannelCount(2);
            conf.setExcludesCurrentProcessAudio(true);
            if let Some(id) = &mic {
                conf.setCaptureMicrophone(true);
                conf.setMicrophoneCaptureDeviceID(id.as_deref().map(NSString::from_str).as_deref());
            }
            let output = Output::alloc().set_ivars(Ivars { to: Mutex::new(to), mic: Mutex::new(None) });
            let output: Retained<Output> = msg_send![super(output), init];
            let stream = SCStream::initWithFilter_configuration_delegate(SCStream::alloc(), &filter, &conf, Some(ProtocolObject::from_ref(&*output)));
            let queue = DispatchQueue::new("openwhy.interview.sound", None);
            for kind in [SCStreamOutputType::Screen].into_iter().chain(mac.then_some(SCStreamOutputType::Audio)).chain(mic.is_some().then_some(SCStreamOutputType::Microphone)) {
                stream
                    .addStreamOutput_type_sampleHandlerQueue_error(ProtocolObject::from_ref(&*output), kind, Some(&queue))
                    .map_err(|e| anyhow!("{}", e.localizedDescription()))?;
            }
            // Before it starts: it is stopped too if the answer is only late.
            let sound = SystemSound { stream, _output: output, _queue: queue };
            wait_err(|b| sound.stream.startCaptureWithCompletionHandler(Some(b))).context("listening to the Mac's sound")?;
            Ok(sound)
        }
    }
}

impl Drop for SystemSound {
    fn drop(&mut self) {
        let _ = unsafe { wait_err(|b| self.stream.stopCaptureWithCompletionHandler(Some(b))) };
    }
}
