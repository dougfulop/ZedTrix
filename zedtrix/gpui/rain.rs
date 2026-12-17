//! ZedTrix's instanced, display-driven background. Each scene owns its
//! immutable GPU inputs. Metal retains them across overlapping submissions.
use anyhow::{Context, Result, ensure};
use gpui::PaintSurface;
use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_foundation::NSString;
use objc2_metal::{
    MTLBuffer, MTLDevice, MTLOrigin, MTLPixelFormat, MTLPrimitiveType, MTLRegion,
    MTLRenderCommandEncoder, MTLRenderPipelineState, MTLResourceOptions, MTLSize, MTLStorageMode,
    MTLTexture, MTLTextureDescriptor, MTLTextureUsage,
};
use std::{
    cell::RefCell,
    ptr::NonNull,
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

type Device = ProtocolObject<dyn MTLDevice>;
type Buffer = Retained<ProtocolObject<dyn MTLBuffer>>;
type Texture = Retained<ProtocolObject<dyn MTLTexture>>;
type Pipeline = Retained<ProtocolObject<dyn MTLRenderPipelineState>>;
static READY: AtomicBool = AtomicBool::new(false);
static FAILED: AtomicBool = AtomicBool::new(false);

pub fn available() -> bool {
    READY.load(Ordering::Relaxed) && !FAILED.load(Ordering::Relaxed)
}

pub(crate) fn disable(error: anyhow::Error) {
    if !FAILED.swap(true, Ordering::Relaxed) {
        log::error!("ZedTrix: falling back to GPUI glyphs: {error:#}");
    }
}

pub(crate) fn pipeline(device: &Device) -> Result<Pipeline> {
    let source = NSString::from_str(include_str!("rain.metal"));
    let library = device
        .newLibraryWithSource_options_error(&source, None)
        .context("building rain shader")?;
    let result = super::metal_renderer::build_pipeline_state(
        device,
        &library,
        "ZedTrix",
        "rain_vertex",
        "rain_fragment",
        MTLPixelFormat::BGRA8Unorm,
        true,
    )?;
    READY.store(true, Ordering::Relaxed);
    Ok(result)
}

#[derive(Default)]
struct Upload<T>(RefCell<Option<(u64, T)>>);
impl<T: Clone> Upload<T> {
    fn get(&self, device: &Device, make: impl FnOnce() -> Result<T>) -> Result<T> {
        let id = device.registryID();
        if let Some((key, cached)) = &*self.0.borrow()
            && *key == id
        {
            return Ok(cached.clone());
        }
        let object = make()?;
        self.0.replace(Some((id, object.clone())));
        Ok(object)
    }
}
fn upload(device: &Device, values: &[f32]) -> Result<Buffer> {
    ensure!(!values.is_empty(), "empty rain buffer");
    // SAFETY: Metal copies the entire initialized slice synchronously.
    unsafe {
        device.newBufferWithBytes_length_options(
            NonNull::from(values).cast(),
            std::mem::size_of_val(values),
            MTLResourceOptions::StorageModeShared,
        )
    }
    .context("rain buffer")
}

pub struct Mask {
    values: Vec<f32>,
    buffer: Upload<Buffer>,
}
impl Mask {
    pub fn new(values: Vec<f32>) -> Self {
        Self {
            values,
            buffer: Upload(RefCell::new(None)),
        }
    }
    pub fn values(&self) -> &[f32] {
        &self.values
    }
}

pub struct Atlas {
    side: usize,
    pixels: Vec<u8>,
    metrics: Vec<[f32; 4]>,
    texture: Upload<Texture>,
    buffer: Upload<Buffer>,
}
impl Atlas {
    pub fn new(side: usize, pixels: Vec<u8>, metrics: Vec<[f32; 4]>) -> Self {
        Self {
            side,
            pixels,
            metrics,
            texture: Upload(RefCell::new(None)),
            buffer: Upload(RefCell::new(None)),
        }
    }
    fn texture(&self, device: &Device) -> Result<Texture> {
        self.texture.get(device, || {
            let side = self.side;
            ensure!(
                (1..=8192).contains(&side) && side.checked_mul(side) == Some(self.pixels.len()),
                "bad rain atlas size"
            );
            let descriptor = MTLTextureDescriptor::new();
            // SAFETY: Validated nonzero square within Metal texture limits.
            unsafe {
                descriptor.setWidth(side);
                descriptor.setHeight(side);
            }
            descriptor.setPixelFormat(MTLPixelFormat::R8Unorm);
            descriptor.setStorageMode(MTLStorageMode::Shared);
            descriptor.setUsage(MTLTextureUsage::ShaderRead);
            let texture = device
                .newTextureWithDescriptor(&descriptor)
                .context("rain atlas")?;
            let region = MTLRegion {
                origin: MTLOrigin { x: 0, y: 0, z: 0 },
                size: MTLSize {
                    width: side,
                    height: side,
                    depth: 1,
                },
            };
            // SAFETY: The R8 square above is validated before copying all rows.
            unsafe {
                texture.replaceRegion_mipmapLevel_withBytes_bytesPerRow(
                    region,
                    0,
                    NonNull::from(self.pixels.as_slice()).cast(),
                    side,
                )
            };
            Ok(texture)
        })
    }
}

pub struct Layer {
    pub atlas: Rc<Atlas>,
    pub cover: Rc<Mask>,
    pub grid: [usize; 2],
    pub clock: Instant,
    pub animate: bool,
    pub params: [[f32; 4]; 12],
    pub palette: [[f32; 4]; 32],
    pub rows: Vec<[[f32; 4]; 3]>,
    pub columns: Vec<[[f32; 4]; 4]>,
    pub letters: Vec<[[f32; 4]; 3]>,
    pub alphabet: Vec<f32>,
    pub cells: Vec<[f32; 2]>,
    resources: Upload<Buffer>,
}
impl Layer {
    pub fn new(atlas: Rc<Atlas>, cover: Rc<Mask>, grid: [usize; 2], clock: Instant) -> Self {
        Self {
            atlas,
            cover,
            grid,
            clock,
            animate: true,
            params: [[0.; 4]; 12],
            palette: [[0.; 4]; 32],
            rows: Vec::with_capacity(grid[1]),
            columns: Vec::with_capacity(grid[0]),
            letters: Vec::new(),
            alphabet: Vec::new(),
            cells: vec![[0.; 2]; grid[0] * grid[1]],
            resources: Upload(RefCell::new(None)),
        }
    }

    fn metadata(&self, device: &Device) -> Result<Buffer> {
        self.resources.get(device, || {
            let [columns, rows] = self.grid;
            ensure!(
                (1..=1200).contains(&columns)
                    && (1..=640).contains(&rows)
                    && self.rows.len() == rows
                    && self.columns.len() == columns
                    && self.cells.len() == rows * columns
                    && self.cover.values.len() == rows * columns
                    && self.atlas.metrics.len() == 384
                    && self.alphabet.len() == 256
                    && self.params[2][0] >= 1.
                    && self.params[2][0] <= 192.
                    && (0.0..=64.).contains(&self.params[2][1]),
                "invalid rain field"
            );
            let mut data = Vec::with_capacity(
                256 + rows * 12 + columns * 16 + self.letters.len() * 12 + rows * columns * 2,
            );
            data.extend_from_slice(&self.alphabet);
            data.extend_from_slice(self.rows.as_flattened().as_flattened());
            data.extend_from_slice(self.columns.as_flattened().as_flattened());
            data.extend_from_slice(self.letters.as_flattened().as_flattened());
            data.extend_from_slice(self.cells.as_flattened());
            upload(device, &data)
        })
    }

    pub(crate) fn encode(
        &self,
        device: &Device,
        surface: &PaintSurface,
        pipeline: &ProtocolObject<dyn MTLRenderPipelineState>,
        encoder: &ProtocolObject<dyn MTLRenderCommandEncoder>,
    ) -> Result<()> {
        let atlas = self.atlas.texture(device)?;
        let metadata = self.metadata(device)?;
        let metrics = self
            .atlas
            .buffer
            .get(device, || upload(device, self.atlas.metrics.as_flattened()))?;
        let mask = self
            .cover
            .buffer
            .get(device, || upload(device, self.cover.values()))?;
        let [columns, rows] = self.grid;
        let area = surface.bounds;
        let clip = area.intersect(&surface.content_mask.bounds);
        let elapsed = if self.animate {
            self.clock.elapsed().as_secs_f32().min(0.24)
        } else {
            0.
        };
        let mut constants = [[0_f32; 4]; 48];
        constants[0] = [
            area.origin.x.0,
            area.origin.y.0,
            self.atlas.side as f32,
            elapsed,
        ];
        constants[1] = [clip.left().0, clip.top().0, clip.right().0, clip.bottom().0];
        constants[2] = [columns as f32, rows as f32, self.letters.len() as f32, 0.];
        constants[4..16].copy_from_slice(&self.params);
        constants[16..].copy_from_slice(&self.palette);
        encoder.setRenderPipelineState(pipeline);
        let count = columns * (rows + 1) + self.letters.len() * 7;
        // SAFETY: rain.metal binds these contiguous arrays at slots 3–6. Each
        // instance represents one grid cell or one of seven letter/trail quads.
        // The atlas and mask checks in metadata bound the shader's reads.
        unsafe {
            encoder.setVertexBytes_length_atIndex(
                NonNull::from(&constants).cast(),
                std::mem::size_of_val(&constants),
                3,
            );
            encoder.setVertexBuffer_offset_atIndex(Some(&metadata), 0, 4);
            encoder.setVertexBuffer_offset_atIndex(Some(&metrics), 0, 5);
            encoder.setVertexBuffer_offset_atIndex(Some(&mask), 0, 6);
            encoder.setFragmentTexture_atIndex(Some(&atlas), 0);
            encoder.drawPrimitives_vertexStart_vertexCount_instanceCount(
                MTLPrimitiveType::TriangleStrip,
                0,
                4,
                count,
            );
        }
        Ok(())
    }
}
