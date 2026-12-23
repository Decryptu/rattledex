// Buffered output on the stack. The heap would cost a few system calls and page faults
// for every run, which is a large part of a run this short.

use std::os::linux;

/// Most Pokemon fit, and leave in one write; the largest take four. Every page of stack that
/// the buffer covers is a page fault, at about a microsecond each.
pub const ROOM: usize = 8 * 1024;

/// Writes through a buffer that its caller owns: Rattle copies a returned array rather than
/// building it in place, which would touch its pages twice.
pub struct Out<'a> {
    fd: u32,
    len: usize,
    /// Set once a write fails, as on a full disk.
    pub failed: bool,
    buf: &'a mut [u8],
}

impl<'a> Out<'a> {
    pub fn new(fd: u32, buf: &'a mut [u8]) -> Out<'a> {
        Out { fd, len: 0, failed: false, buf }
    }

    pub fn byte(&mut self, byte: u8) {
        if self.len == self.buf.len() {
            self.flush();
        }
        self.buf[self.len] = byte;
        self.len += 1;
    }

    pub fn bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.byte(byte);
        }
    }

    pub fn flush(&mut self) {
        if !write_all(self.fd, &self.buf[..self.len]) {
            self.failed = true;
        }
        self.len = 0;
    }
}

/// A write may take only some of the bytes, or be interrupted by a signal. Gives false if it fails.
pub fn write_all(fd: u32, bytes: &[u8]) -> bool {
    let mut rest = bytes;
    while !rest.is_empty() {
        let written = linux::write(fd, rest);
        if written == -4 {
            continue; // EINTR
        }
        if written <= 0 {
            return false;
        }
        rest = &rest[written as usize..];
    }
    true
}
