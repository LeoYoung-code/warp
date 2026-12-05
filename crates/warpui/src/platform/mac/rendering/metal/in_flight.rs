use std::collections::VecDeque;

use metal::{CommandBuffer, MTLCommandBufferStatus};

const MAX_IN_FLIGHT_FRAMES: usize = 2;

#[derive(Default)]
pub(super) struct InFlightFrames {
    command_buffers: VecDeque<CommandBuffer>,
}

impl InFlightFrames {
    pub(super) fn prepare_frame(&mut self) {
        while self.command_buffers.front().is_some_and(|buffer| {
            matches!(
                buffer.status(),
                MTLCommandBufferStatus::Completed | MTLCommandBufferStatus::Error
            )
        }) {
            self.command_buffers.pop_front();
        }

        // 限制在途帧数，避免异步提交积压资源和输入延迟。
        if self.command_buffers.len() >= MAX_IN_FLIGHT_FRAMES {
            if let Some(buffer) = self.command_buffers.pop_front() {
                buffer.wait_until_completed();
            }
        }
    }

    pub(super) fn track(&mut self, buffer: CommandBuffer) {
        debug_assert!(self.command_buffers.len() < MAX_IN_FLIGHT_FRAMES);
        self.command_buffers.push_back(buffer);
    }

    pub(super) fn wait_for_texture_upload(&self) {
        // replace_region 在 CPU 上修改共享图集，必须先结束前帧的 GPU 读取。
        for buffer in &self.command_buffers {
            buffer.wait_until_completed();
        }
    }
}

#[cfg(test)]
#[path = "in_flight_tests.rs"]
mod tests;
