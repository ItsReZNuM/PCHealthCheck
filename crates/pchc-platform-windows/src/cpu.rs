use pchc_core::CpuSummary;
use raw_cpuid::CpuId;
use windows::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, LOGICAL_PROCESSOR_RELATIONSHIP, RelationCache,
    RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
};
use windows::Win32::System::Threading::{IsProcessorFeaturePresent, PF_VIRT_FIRMWARE_ENABLED};

pub fn collect_cpu() -> CpuSummary {
    let cpuid = CpuId::new();

    let vendor = cpuid
        .get_vendor_info()
        .map(|v| v.as_str().trim().to_string());
    let brand = cpuid
        .get_processor_brand_string()
        .map(|b| b.as_str().trim().to_string());

    let (family, model, stepping, vmx, svm, mut isa_features) =
        if let Some(fi) = cpuid.get_feature_info() {
            let mut feats = Vec::new();
            if fi.has_sse3() {
                feats.push("SSE3".to_string());
            }
            if fi.has_ssse3() {
                feats.push("SSSE3".to_string());
            }
            if fi.has_sse41() {
                feats.push("SSE4.1".to_string());
            }
            if fi.has_sse42() {
                feats.push("SSE4.2".to_string());
            }
            if fi.has_avx() {
                feats.push("AVX".to_string());
            }
            if fi.has_fma() {
                feats.push("FMA".to_string());
            }
            if fi.has_aesni() {
                feats.push("AES-NI".to_string());
            }
            let svm_flag = cpuid
                .get_extended_processor_and_feature_identifiers()
                .map(|e| e.has_svm())
                .unwrap_or(false);
            (
                Some(u32::from(fi.family_id())),
                Some(u32::from(fi.model_id())),
                Some(u32::from(fi.stepping_id())),
                fi.has_vmx(),
                svm_flag,
                feats,
            )
        } else {
            (None, None, None, false, false, Vec::new())
        };

    if let Some(ext) = cpuid.get_extended_feature_info() {
        if ext.has_avx2() {
            isa_features.push("AVX2".to_string());
        }
        if ext.has_avx512f() {
            isa_features.push("AVX-512F".to_string());
        }
        if ext.has_sha() {
            isa_features.push("SHA".to_string());
        }
    }

    let (base_clock_mhz, max_clock_mhz) = cpuid
        .get_processor_frequency_info()
        .map(|f| {
            let base = u32::from(f.processor_base_frequency());
            let max = u32::from(f.processor_max_frequency());
            (
                (base > 0).then_some(base),
                (max > 0).then_some(max),
            )
        })
        .unwrap_or((None, None));

    let topology = query_windows_cpu_topology();
    // SAFETY: IsProcessorFeaturePresent is a stateless read-only Win32 query.
    let virt_enabled = unsafe { IsProcessorFeaturePresent(PF_VIRT_FIRMWARE_ENABLED).as_bool() };

    CpuSummary {
        vendor,
        brand,
        family,
        model,
        stepping,
        physical_cores: topology.physical_cores,
        logical_threads: topology.logical_threads,
        base_clock_mhz,
        max_clock_mhz,
        l1_cache_kb: topology.l1_kb,
        l2_cache_kb: topology.l2_kb,
        l3_cache_kb: topology.l3_kb,
        virtualization_supported: Some(vmx || svm),
        virtualization_enabled_in_firmware: Some(virt_enabled),
        isa_features,
    }
}

struct CpuTopology {
    physical_cores: Option<u32>,
    logical_threads: Option<u32>,
    l1_kb: Option<u32>,
    l2_kb: Option<u32>,
    l3_kb: Option<u32>,
}

fn query_windows_cpu_topology() -> CpuTopology {
    let mut cores = 0u32;
    let mut threads = 0u32;

    if let Some(buf) = get_logical_proc_buffer(RelationProcessorCore) {
        iterate_proc_info(&buf, |info| {
            cores += 1;
            // SAFETY: Relationship == RelationProcessorCore guarantees Anonymous.Processor is active.
            unsafe {
                let count = info.Anonymous.Processor.GroupCount as usize;
                let masks = std::slice::from_raw_parts(
                    info.Anonymous.Processor.GroupMask.as_ptr(),
                    count,
                );
                for m in masks {
                    threads += m.Mask.count_ones();
                }
            }
        });
    }

    let mut l1 = 0u32;
    let mut l2 = 0u32;
    let mut l3 = 0u32;
    if let Some(buf) = get_logical_proc_buffer(RelationCache) {
        iterate_proc_info(&buf, |info| {
            // SAFETY: Relationship == RelationCache guarantees Anonymous.Cache is active.
            unsafe {
                let c = info.Anonymous.Cache;
                let kb = c.CacheSize / 1024;
                match c.Level {
                    1 => l1 += kb,
                    2 => l2 += kb,
                    3 => l3 += kb,
                    _ => {}
                }
            }
        });
    }

    CpuTopology {
        physical_cores: (cores > 0).then_some(cores),
        logical_threads: (threads > 0).then_some(threads),
        l1_kb: (l1 > 0).then_some(l1),
        l2_kb: (l2 > 0).then_some(l2),
        l3_kb: (l3 > 0).then_some(l3),
    }
}

fn get_logical_proc_buffer(relation: LOGICAL_PROCESSOR_RELATIONSHIP) -> Option<Vec<u8>> {
    let mut len = 0u32;
    // SAFETY: First call queries required buffer length with None buffer.
    let _ = unsafe { GetLogicalProcessorInformationEx(relation, None, &mut len) };
    if len == 0 {
        return None;
    }
    let mut buf = vec![0u8; len as usize];
    // SAFETY: Buffer is allocated to exact byte length returned by Windows.
    let ok = unsafe {
        GetLogicalProcessorInformationEx(
            relation,
            Some(buf.as_mut_ptr().cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>()),
            &mut len,
        )
    };
    if ok.is_ok() {
        buf.truncate(len as usize);
        Some(buf)
    } else {
        None
    }
}

fn iterate_proc_info(
    buf: &[u8],
    mut f: impl FnMut(&SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX),
) {
    let mut offset = 0usize;
    while offset + std::mem::size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>() <= buf.len() {
        // SAFETY: Alignment & bounds verified; Windows structures are packed sequentially by Size.
        let info = unsafe {
            &*(buf
                .as_ptr()
                .add(offset)
                .cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>())
        };
        if info.Size == 0 {
            break;
        }
        f(info);
        offset += info.Size as usize;
    }
}
