use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use metal::{
    CommandBuffer, CommandQueueRef, Device, MTLCommandBufferStatus, SharedEvent, SharedEventRef,
};
use objc::rc::autoreleasepool;

use super::{InFlightFrames, MAX_IN_FLIGHT_FRAMES};

struct ReleaseOnDrop(SharedEvent);

impl Drop for ReleaseOnDrop {
    fn drop(&mut self) {
        self.0.set_signaled_value(1);
    }
}

fn blocked_frame(queue: &CommandQueueRef, event: &SharedEventRef) -> CommandBuffer {
    let buffer = queue.new_command_buffer();
    buffer.encode_wait_for_event(event, 1);
    buffer.commit();
    buffer.to_owned()
}

#[test]
#[ignore = "需要真实 Metal 设备"]
fn permits_next_frame_while_gpu_is_busy_below_limit() {
    autoreleasepool(|| {
        let device = Device::system_default().expect("测试需要 Metal 设备");
        let queue = device.new_command_queue();
        let event = device.new_shared_event();
        let _release = ReleaseOnDrop(event.to_owned());
        let mut frames = InFlightFrames::default();
        frames.track(blocked_frame(&queue, &event));
        let (sender, receiver) = mpsc::channel();
        let worker = thread::spawn(move || {
            frames.prepare_frame();
            sender.send(frames).unwrap();
        });

        let result = receiver.recv_timeout(Duration::from_secs(2));
        event.set_signaled_value(1);
        worker.join().unwrap();
        let frames = result.expect("未达到上限时不应等待 GPU");
        assert_eq!(frames.command_buffers.len(), 1);
        frames.wait_for_texture_upload();
    });
}

#[test]
#[ignore = "需要真实 Metal 设备"]
fn waits_for_oldest_frame_at_in_flight_limit() {
    autoreleasepool(|| {
        let device = Device::system_default().expect("测试需要 Metal 设备");
        let queue = device.new_command_queue();
        let event = device.new_shared_event();
        let _release = ReleaseOnDrop(event.to_owned());
        let mut frames = InFlightFrames::default();
        let oldest = blocked_frame(&queue, &event);
        frames.track(oldest.to_owned());
        for _ in 1..MAX_IN_FLIGHT_FRAMES {
            frames.track(blocked_frame(&queue, &event));
        }
        let (started_sender, started_receiver) = mpsc::channel();
        let (sender, receiver) = mpsc::channel();
        let worker = thread::spawn(move || {
            started_sender.send(()).unwrap();
            frames.prepare_frame();
            sender.send(frames).unwrap();
        });

        started_receiver.recv().unwrap();
        let blocked = receiver.recv_timeout(Duration::from_millis(50));
        event.set_signaled_value(1);
        worker.join().unwrap();
        assert!(matches!(blocked, Err(RecvTimeoutError::Timeout)));
        let frames = receiver.recv().unwrap();
        assert_eq!(frames.command_buffers.len(), MAX_IN_FLIGHT_FRAMES - 1);
        assert_eq!(oldest.status(), MTLCommandBufferStatus::Completed);
        frames.wait_for_texture_upload();
    });
}

#[test]
#[ignore = "需要真实 Metal 设备"]
fn texture_upload_waits_for_all_pending_gpu_reads() {
    autoreleasepool(|| {
        let device = Device::system_default().expect("测试需要 Metal 设备");
        let queue = device.new_command_queue();
        let event = device.new_shared_event();
        let _release = ReleaseOnDrop(event.to_owned());
        let mut frames = InFlightFrames::default();
        for _ in 0..MAX_IN_FLIGHT_FRAMES {
            frames.track(blocked_frame(&queue, &event));
        }
        let (started_sender, started_receiver) = mpsc::channel();
        let (sender, receiver) = mpsc::channel();
        let worker = thread::spawn(move || {
            started_sender.send(()).unwrap();
            frames.wait_for_texture_upload();
            sender.send(frames).unwrap();
        });

        started_receiver.recv().unwrap();
        let blocked = receiver.recv_timeout(Duration::from_millis(50));
        event.set_signaled_value(1);
        worker.join().unwrap();
        assert!(matches!(blocked, Err(RecvTimeoutError::Timeout)));
        let mut frames = receiver.recv().unwrap();
        for buffer in &frames.command_buffers {
            assert_eq!(buffer.status(), MTLCommandBufferStatus::Completed);
        }
        frames.prepare_frame();
        assert_eq!(frames.command_buffers.len(), 0);
    });
}
