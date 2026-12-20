//! The preference is an upper bound. Keep memory-heavy decoders out of
//! wide batches even when the machine reports many logical processors.
pub(crate) fn core_limit(cores:usize)->usize {
    cores.saturating_sub(if cores<=4 {1}else{2}).max(1)
}

pub(crate) fn cores()->usize {
    std::thread::available_parallelism().map_or(4,usize::from)
}

pub(super) fn default_workers()->usize {
    (cores()/2).max(1)
}

pub(super) fn workers(requested:usize,items:usize,heavy:bool)->usize {
    batch_size(requested,items,heavy,cores())
}

fn batch_size(requested:usize,items:usize,heavy:bool,cpu:usize)->usize {
    let max=if heavy {2} else {18};
    requested.min(items).min(core_limit(cpu)).clamp(1,max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_limits_respect_memory_cores_and_small_selections(){
        for (cpu,expected) in [(1,1),(4,3),(8,6),(20,18)] {
            assert_eq!(batch_size(100,32,false,cpu),expected);
            assert_eq!(batch_size(100,32,true,cpu),expected.min(2));
            assert_eq!(batch_size(1,32,false,cpu),1);
            assert_eq!(batch_size(100,0,false,cpu),1);
        }
        assert_eq!(batch_size(7,3,false,16),3);
    }
}
