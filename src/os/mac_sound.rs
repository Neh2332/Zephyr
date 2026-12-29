use std::ffi::c_void;
use std::ptr::NonNull;

use objc2_core_audio::*;

fn read<T: Copy + Default>(object: AudioObjectID, what: AudioObjectPropertySelector, most: usize) -> Vec<T> {
    let place = AudioObjectPropertyAddress { mSelector: what, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain };
    let (mut held, each) = (vec![T::default(); most], size_of::<T>());
    let mut long = (most * each) as u32;
    let told = unsafe { AudioObjectGetPropertyData(object, NonNull::from(&place), 0, std::ptr::null(), NonNull::from(&mut long), NonNull::new_unchecked(held.as_mut_ptr() as *mut c_void)) };
    held.truncate(if told == 0 { long as usize / each } else { 0 });
    held
}

pub fn others_listen() -> bool {
    read::<AudioObjectID>(kAudioObjectSystemObject as AudioObjectID, kAudioHardwarePropertyProcessObjectList, 512).into_iter().any(|one| {
        read::<u32>(one, kAudioProcessPropertyIsRunningInput, 1) == [1] && read::<i32>(one, kAudioProcessPropertyPID, 1).first().is_some_and(|pid| *pid as u32 != std::process::id())
    })
}
