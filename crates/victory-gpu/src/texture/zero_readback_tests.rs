//! Verify useful row bytes (not padding) before and after the real texture clear.
//! Record both sizes before submission to exercise source lifetime across growth.
use super::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};

#[test]
#[ignore = "requires a D3D12 device"]
fn texture_zeros_replace_every_mip_before_submission() {
    let host = crate::host::host().expect("D3D12 required");
    let list = host.new_list().unwrap();
    list.close();
    list.reset();
    let mut reads = Vec::new();
    // SAFETY: all resources, command lists and mapped data survive GPU completion.
    unsafe {
        for (width, height) in [(59u64, 19u32), (2049, 600)] {
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: width,
                Height: height,
                DepthOrArraySize: 2,
                MipLevels: 3,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                ..Default::default()
            };
            let heap = D3D12_HEAP_PROPERTIES {
                Type: D3D12_HEAP_TYPE_DEFAULT,
                ..Default::default()
            };
            let mut dst: Option<ID3D12Resource> = None;
            host.device
                .CreateCommittedResource(
                    &heap,
                    D3D12_HEAP_FLAG_NONE,
                    &desc,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    None,
                    &mut dst,
                )
                .unwrap();
            let dst = dst.unwrap();
            let mut fp = [D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(); 6];
            let mut rows = [0; 6];
            let mut widths = [0; 6];
            let mut total = 0;
            host.device.GetCopyableFootprints(
                &desc,
                0,
                6,
                0,
                Some(fp.as_mut_ptr()),
                Some(rows.as_mut_ptr()),
                Some(widths.as_mut_ptr()),
                Some(&mut total),
            );
            let (seed, data) = list.upload(host, total).unwrap();
            std::ptr::write_bytes(data, 0xab, total as usize);
            let at = |r: &ID3D12Resource, i: usize, buffer: bool| {
                if buffer {
                    D3D12_TEXTURE_COPY_LOCATION {
                        pResource: std::mem::transmute_copy(r),
                        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                            PlacedFootprint: fp[i],
                        },
                    }
                } else {
                    D3D12_TEXTURE_COPY_LOCATION {
                        pResource: std::mem::transmute_copy(r),
                        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                            SubresourceIndex: i as u32,
                        },
                    }
                }
            };
            for i in 0..6 {
                list.list.CopyTextureRegion(
                    &at(&dst, i, false),
                    0,
                    0,
                    0,
                    &at(&seed, i, true),
                    None,
                );
            }
            let barrier = |from, to| crate::host::transition(&dst, from, to);
            list.list.ResourceBarrier(&[barrier(
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            )]);
            let before = host.read_back_buffer(total).unwrap();
            for i in 0..6 {
                list.list.CopyTextureRegion(
                    &at(&before, i, true),
                    0,
                    0,
                    0,
                    &at(&dst, i, false),
                    None,
                );
            }
            list.list.ResourceBarrier(&[barrier(
                D3D12_RESOURCE_STATE_COPY_SOURCE,
                D3D12_RESOURCE_STATE_COPY_DEST,
            )]);
            zeros(&list, host, &dst);
            list.list.ResourceBarrier(&[crate::host::transition(
                &dst,
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            )]);
            let back = host.read_back_buffer(total).unwrap();
            for i in 0..6 {
                list.list.CopyTextureRegion(
                    &at(&back, i, true),
                    0,
                    0,
                    0,
                    &at(&dst, i, false),
                    None,
                );
            }
            reads.push((dst, before, back, fp, rows, widths));
        }
        list.close();
        host.execute(&[&list]);
        let fence: ID3D12Fence = host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
        host.queue().Signal(&fence, 1).unwrap();
        fence
            .SetEventOnCompletion(1, windows::Win32::Foundation::HANDLE::default())
            .unwrap();
        assert_eq!(fence.GetCompletedValue(), 1);
        for (_, before, after, fp, rows, widths) in reads.iter() {
            for (back, expected) in [(before, 0xab), (after, 0)] {
                let mut data = std::ptr::null_mut();
                back.Map(0, None, Some(&mut data)).unwrap();
                for i in 0..6 {
                    for row in 0..rows[i] {
                        let offset = fp[i].Offset as usize
                            + row as usize * fp[i].Footprint.RowPitch as usize;
                        assert!(
                            std::slice::from_raw_parts(
                                data.cast::<u8>().add(offset),
                                widths[i] as usize
                            )
                            .iter()
                            .all(|&x| x == expected)
                        );
                    }
                }
                back.Unmap(0, None);
            }
        }
    }
}
