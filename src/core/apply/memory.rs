/// Reading and writing 32-bit values in another process. The real implementation uses Windows
/// APIs; tests use an in-memory fake.
pub trait ProcessMemory {
    fn read_int32(&mut self, address: usize) -> Option<i32>;
    fn write_int32(&mut self, address: usize, value: i32) -> bool;
}
