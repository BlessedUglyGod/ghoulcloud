//! Media keys, headset buttons and the Windows media panel, through the system's own media controls.
//! Presses go straight to the audio thread, so they work while the window is minimized.
use super::{
    player::{Deck, Remote},
    Track,
};
use ghoulcloud::flow::DoublePress;
use std::{sync::Mutex, time::Instant};
use windows::{
    core::{factory, Result, HSTRING},
    Foundation::{TypedEventHandler, Uri},
    Media::{
        MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls,
        SystemMediaTransportControlsButton as Button,
        SystemMediaTransportControlsButtonPressedEventArgs as Pressed,
    },
    Storage::Streams::RandomAccessStreamReference,
    Win32::{
        Foundation::HWND,
        System::{Com::CoIncrementMTAUsage, WinRT::ISystemMediaTransportControlsInterop},
    },
};

pub(super) struct Keys {
    controls: SystemMediaTransportControls,
    shown: Mutex<Option<String>>,
}
impl Keys {
    pub(super) fn new(window: isize, remote: Remote) -> Result<Self> {
        // The audio thread talks to the controls as well and has no COM of its own.
        unsafe { CoIncrementMTAUsage()? };
        let interop: ISystemMediaTransportControlsInterop =
            factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
        let controls: SystemMediaTransportControls =
            unsafe { interop.GetForWindow(HWND(window as *mut _))? };
        controls.SetIsPlayEnabled(true)?;
        controls.SetIsPauseEnabled(true)?;
        controls.SetIsNextEnabled(true)?;
        controls.SetIsPreviousEnabled(true)?;
        controls.SetIsStopEnabled(true)?;
        controls.SetPlaybackStatus(MediaPlaybackStatus::Closed)?;
        let twice = Mutex::new(DoublePress::default());
        controls.ButtonPressed(&TypedEventHandler::new(move |_, args: &Option<Pressed>| {
            let Some(button) = args.as_ref().and_then(|a| a.Button().ok()) else {
                return Ok(());
            };
            match button {
                // One key does both: Windows says which of the two it means now.
                Button::Play | Button::Pause => {
                    let double = twice.lock().is_ok_and(|mut d| d.press(Instant::now()));
                    if double {
                        remote.next();
                    } else if button == Button::Play {
                        remote.play();
                    } else {
                        remote.pause();
                    }
                }
                Button::Next => remote.next(),
                Button::Previous => remote.back(),
                Button::Stop => remote.pause(),
                _ => {}
            }
            Ok(())
        }))?;
        Ok(Self {
            controls,
            shown: Mutex::new(None),
        })
    }
    /// What the Windows media panel shows. Called by the audio thread after every change.
    pub(super) fn show(&self, d: &Deck) {
        let _ = self.try_show(d);
    }
    fn try_show(&self, d: &Deck) -> Result<()> {
        let Some(t) = &d.track else {
            return self.controls.SetPlaybackStatus(MediaPlaybackStatus::Closed);
        };
        if let Ok(mut shown) = self.shown.lock() {
            if shown.as_ref() != Some(&t.id) {
                let up = self.controls.DisplayUpdater()?;
                up.ClearAll()?;
                up.SetType(MediaPlaybackType::Music)?;
                let m = up.MusicProperties()?;
                m.SetTitle(&HSTRING::from(&t.title))?;
                if t.artist != Track::NO_ARTIST {
                    m.SetArtist(&HSTRING::from(&t.artist))?;
                }
                if let Some(url) = &t.cover_url {
                    let at = Uri::CreateUri(&HSTRING::from(url))?;
                    up.SetThumbnail(&RandomAccessStreamReference::CreateFromUri(&at)?)?;
                }
                up.Update()?;
                *shown = Some(t.id.clone());
            }
        }
        self.controls.SetPlaybackStatus(if d.playing || d.loading {
            MediaPlaybackStatus::Playing
        } else {
            MediaPlaybackStatus::Paused
        })
    }
}
