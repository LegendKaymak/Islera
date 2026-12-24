//! The speakers' volume and level. Adapted from PixelPerch
//! `src/popups/sources.rs` and `src/controls/audio.rs` (MIT).

use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl, IAudioMeterInformation};
use windows::Win32::Media::Audio::{
    AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, EDataFlow, ERole, IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator, eConsole, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, STGM_READ};
use windows::core::{PCWSTR, Result, implement};

use crate::{News, Post, log};

#[implement(IAudioEndpointVolumeCallback)]
struct OnVolume(Post);

impl IAudioEndpointVolumeCallback_Impl for OnVolume_Impl {
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        // SAFETY: Windows passes a valid pointer for the time of the call.
        if let Some(d) = unsafe { data.as_ref() } {
            self.0.send(News::Volume(d.fMasterVolume, d.bMuted.as_bool()));
        }
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct OnDevice(Post);

impl IMMNotificationClient_Impl for OnDevice_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        // Binding anew isn't allowed in here; the main thread does it.
        if flow == eRender && role == eConsole {
            self.0.send(News::AudioDevice);
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

struct Speakers {
    name: Option<String>,
    volume: IAudioEndpointVolume,
    meter: Option<IAudioMeterInformation>,
    callback: IAudioEndpointVolumeCallback,
}

impl Drop for Speakers {
    fn drop(&mut self) {
        // SAFETY: registered in `bind`, taken out once.
        let _ = unsafe { self.volume.UnregisterControlChangeNotify(&self.callback) };
    }
}

pub struct Audio {
    post: Post,
    devices: IMMDeviceEnumerator,
    client: IMMNotificationClient,
    speakers: Option<Speakers>,
}

impl Audio {
    pub fn new(post: Post) -> Result<Self> {
        // SAFETY: plain COM calls on a thread ready for COM.
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let client: IMMNotificationClient = OnDevice(post.clone()).into();
            devices.RegisterEndpointNotificationCallback(&client)?;
            let mut a = Self { post, devices, client, speakers: None };
            a.rebind();
            Ok(a)
        }
    }

    /// On to the speakers that are the default now.
    pub fn rebind(&mut self) {
        self.speakers = None;
        self.speakers = self.bind().inspect_err(|e| log::write(&format!("audio device: {e}"))).ok();
    }

    fn bind(&self) -> Result<Speakers> {
        // SAFETY: plain COM calls.
        unsafe {
            let d = self.devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let volume: IAudioEndpointVolume = d.Activate(CLSCTX_ALL, None)?;
            let meter = d.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None).ok();
            let callback: IAudioEndpointVolumeCallback = OnVolume(self.post.clone()).into();
            volume.RegisterControlChangeNotify(&callback)?;
            let name = d.OpenPropertyStore(STGM_READ).and_then(|s| s.GetValue(&PKEY_Device_FriendlyName)).ok().map(|v| v.to_string()).filter(|n| !n.is_empty());
            Ok(Speakers { name, volume, meter, callback })
        }
    }

    /// What the speakers are called.
    pub fn name(&self) -> Option<&str> {
        self.speakers.as_ref()?.name.as_deref()
    }

    /// (level 0 to 1, muted); `None` without speakers.
    pub fn volume(&self) -> Option<(f32, bool)> {
        let v = &self.speakers.as_ref()?.volume;
        // SAFETY: plain COM calls.
        unsafe { Some((v.GetMasterVolumeLevelScalar().ok()?, v.GetMute().ok()?.as_bool())) }
    }

    /// Any level above nothing also unmutes, as Windows' own slider does.
    pub fn set_volume(&self, level: f32) -> Result<()> {
        let Some(s) = &self.speakers else { return Ok(()) };
        // SAFETY: a null context is allowed and means "nobody in particular".
        unsafe {
            s.volume.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), std::ptr::null())?;
            if s.volume.GetMute()?.as_bool() != (level <= 0.0) {
                s.volume.SetMute(level <= 0.0, std::ptr::null())?;
            }
        }
        Ok(())
    }

    pub fn toggle_mute(&self) -> Result<()> {
        let Some(s) = &self.speakers else { return Ok(()) };
        // SAFETY: as above.
        unsafe { s.volume.SetMute(!s.volume.GetMute()?.as_bool(), std::ptr::null()) }
    }

    /// How loud it is right now, 0 to 1.
    pub fn level(&self) -> Option<f32> {
        // SAFETY: a plain COM call.
        unsafe { self.speakers.as_ref()?.meter.as_ref()?.GetPeakValue().ok() }
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        self.speakers = None;
        // SAFETY: registered in `new`, taken out once.
        let _ = unsafe { self.devices.UnregisterEndpointNotificationCallback(&self.client) };
    }
}
