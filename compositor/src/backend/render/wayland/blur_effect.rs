use std::{
    borrow::{Borrow, BorrowMut},
    cell::RefCell,
    collections::HashMap,
    sync::{LazyLock, Mutex, RwLock},
};

use glam::{Affine2, Mat3, Vec2};
use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            Bind, BlitFrame, Color32F, ContextId, Frame, FrameContext, ImportAll, Offscreen,
            Renderer, Texture, TextureFilter,
            element::{Element, Id, Kind, RenderElement, UnderlyingStorage},
            gles::{
                GlesError, GlesFrame, GlesPixelProgram, GlesRenderer, GlesTexProgram, GlesTexture,
                Uniform, UniformName, UniformType, UniformValue, element::PixelShaderElement, ffi,
            },
            glow::GlowRenderer,
            sync::SyncPoint,
            utils::{CommitCounter, DamageSet},
        },
    },
    utils::{
        Buffer, Logical, Physical, Point, Rectangle, Scale, Size, Transform, user_data::UserDataMap,
    },
    wayland::compositor::SurfaceData,
};
use tracing::trace;

use crate::{
    backend::render::{element::AsGlowRenderer, wayland::clipped_surface::ClippingShader},
    wayland::handlers::background_effect::ComputedBlurRegionCachedState,
};

pub static BLUR_DOWNSAMPLE_SHADER: &str = include_str!("../shaders/blur_downsample.frag");
pub static BLUR_UPSAMPLE_SHADER: &str = include_str!("../shaders/blur_upsample.frag");
pub static LIQUID_GLASS_SHADER: &str = include_str!("../shaders/liquid_glass.frag");
pub static LIQUID_GLASS_RIM_SHADER: &str = include_str!("../shaders/liquid_glass_rim.frag");

/// Orbit: draws blurred surfaces as liquid glass instead of flat frost.
pub struct LiquidGlassShader(pub GlesTexProgram);

impl LiquidGlassShader {
    pub fn get<R: AsGlowRenderer>(renderer: &R) -> GlesTexProgram {
        Borrow::<GlesRenderer>::borrow(renderer.glow_renderer())
            .egl_context()
            .user_data()
            .get::<LiquidGlassShader>()
            .expect("Custom Shaders not initialized")
            .0
            .clone()
    }
}

/// How far past a glass surface the backdrop is captured, in logical pixels.
/// Covers the largest refraction pull the config allows.
const GLASS_MARGIN: f64 = 32.0;

/// Orbit: draws the lit stroke of liquid glass, above the surface.
pub struct LiquidGlassRimShader(pub GlesPixelProgram);

impl LiquidGlassRimShader {
    pub fn get<R: AsGlowRenderer>(renderer: &R) -> GlesPixelProgram {
        Borrow::<GlesRenderer>::borrow(renderer.glow_renderer())
            .egl_context()
            .user_data()
            .get::<LiquidGlassRimShader>()
            .expect("Custom Shaders not initialized")
            .0
            .clone()
    }
}

/// Liquid glass values the shaders take, already clamped.
#[derive(Debug, Clone, Copy, PartialEq)]
struct GlassParams {
    bezel: f32,
    refraction: f32,
    chromatic: f32,
    /// Replaces the caller's blur strength. 0 is clear glass.
    blur: usize,
    falloff: f32,
    saturation: f32,
    brightness: f32,
    contrast: f32,
    grain: f32,
    rim: f32,
    stroke_width: f32,
    /// Radians from straight up.
    light_angle: f32,
    sheen: f32,
    glint: f32,
}

/// Follows the `liquid_glass` key. `None` while it is off.
static LIQUID_GLASS: RwLock<Option<GlassParams>> = RwLock::new(None);

/// Follows the `liquid_glass` key's force rules, which apply with glass off
/// too.
static FORCE_RULES: LazyLock<RwLock<cosmic_comp_config::LiquidGlassConfig>> =
    LazyLock::new(Default::default);

/// Opacity for a window of the app whose ID `app_id` returns, if a force rule
/// covers it. `app_id` is only called when there are rules.
pub fn force_opacity(app_id: impl FnOnce() -> String) -> Option<f32> {
    let rules = FORCE_RULES.read().unwrap();
    if rules.force_rules.is_empty()
        || (rules.force_only_with_glass && LIQUID_GLASS.read().unwrap().is_none())
    {
        return None;
    }
    rules.force_opacity(&app_id()).map(|o| o as f32)
}

/// Whether forced glass covers a window's COSMIC title bar too.
pub fn force_title_bars() -> bool {
    FORCE_RULES.read().unwrap().force_title_bars
}

/// Blur state for glass the compositor forces behind a window, kept apart
/// from any blur the window asks for itself.
#[derive(Default)]
pub struct ForcedBlurState(Mutex<BlurState>);

/// The glass to draw on the output being rendered: none when it's off, or
/// when game mode or battery saving has turned it down there.
fn liquid_glass() -> Option<GlassParams> {
    if !crate::backend::render::effects::glass_allowed() {
        return None;
    }
    *LIQUID_GLASS.read().unwrap()
}

/// Apply the `liquid_glass` settings to every blurred surface.
pub fn set_liquid_glass(config: &cosmic_comp_config::LiquidGlassConfig) {
    let c = config.clamped();
    *FORCE_RULES.write().unwrap() = c.clone();
    *LIQUID_GLASS.write().unwrap() = c.enabled.then_some(GlassParams {
        bezel: c.bezel as f32,
        refraction: c.refraction as f32,
        chromatic: c.chromatic as f32,
        blur: c.blur as usize,
        falloff: c.falloff as f32,
        saturation: c.saturation as f32,
        brightness: c.brightness as f32,
        contrast: c.contrast as f32,
        grain: c.grain as f32,
        rim: c.rim as f32,
        stroke_width: c.stroke_width as f32,
        light_angle: c.light_angle.to_radians() as f32,
        sheen: c.sheen as f32,
        glint: c.glint as f32,
    });
}

/// The glass outline for a surface's blur region: the bounds of the region's
/// parts that fall on the surface, and a region covering exactly that.
/// `None` when nothing of the region is on the surface.
fn glass_shape(
    geometry: Rectangle<f64, Logical>,
    region: &[Rectangle<i32, Logical>],
) -> Option<(Rectangle<f64, Logical>, Vec<Rectangle<i32, Logical>>)> {
    let surface = Rectangle::from_size(geometry.size.to_i32_round());
    let bounds = region
        .iter()
        .filter_map(|rect| rect.intersection(surface))
        .filter(|rect| rect.size.w > 0 && rect.size.h > 0)
        .reduce(|a, b| a.merge(b))?;
    let glass = Rectangle::new(geometry.loc + bounds.loc.to_f64(), bounds.size.to_f64());
    Some((glass, vec![Rectangle::from_size(bounds.size)]))
}

/// What a stroke element was built from. A change rebuilds its uniforms.
#[derive(Debug, Clone, Copy, PartialEq)]
struct RimKey {
    area: Rectangle<i32, Logical>,
    radii: [u8; 4],
    glass: GlassParams,
}

/// Stroke elements by the blur state they belong to, so each keeps its id and
/// only damages when it actually changes. Entries unused for a while are
/// dropped with their surfaces.
#[derive(Default)]
struct RimCache {
    calls: u64,
    entries: HashMap<Id, (RimKey, PixelShaderElement, u64)>,
}

/// How many stroke lookups an unused entry survives.
const RIM_CACHE_TTL: u64 = 4096;

fn rim_element<R: AsGlowRenderer>(
    renderer: &R,
    owner: &Id,
    area: Rectangle<i32, Logical>,
    radii: [u8; 4],
    glass: GlassParams,
) -> Option<GlassRimElement> {
    if glass.rim <= 0.0 || area.size.w <= 0 || area.size.h <= 0 {
        return None;
    }
    let user_data = Borrow::<GlesRenderer>::borrow(renderer.glow_renderer())
        .egl_context()
        .user_data();
    user_data.insert_if_missing(|| RefCell::new(RimCache::default()));
    let mut cache = user_data.get::<RefCell<RimCache>>().unwrap().borrow_mut();
    cache.calls += 1;
    let now = cache.calls;
    if now.is_multiple_of(256) {
        cache
            .entries
            .retain(|_, (_, _, used)| now.saturating_sub(*used) < RIM_CACHE_TTL);
    }

    let key = RimKey { area, radii, glass };
    let uniforms = || {
        vec![
            Uniform::new(
                "corner_radius",
                [
                    radii[0] as f32,
                    radii[1] as f32,
                    radii[2] as f32,
                    radii[3] as f32,
                ],
            ),
            Uniform::new("bezel", glass.bezel),
            Uniform::new("rim", glass.rim),
            Uniform::new("stroke_width", glass.stroke_width),
            Uniform::new("light_angle", glass.light_angle),
            Uniform::new("sheen", glass.sheen),
            Uniform::new("glint", glass.glint),
            Uniform::new("falloff", glass.falloff),
        ]
    };
    let entry = cache.entries.entry(owner.clone()).or_insert_with(|| {
        (
            key,
            PixelShaderElement::new(
                LiquidGlassRimShader::get(renderer),
                area,
                None,
                1.0,
                uniforms(),
                Kind::Unspecified,
            ),
            now,
        )
    });
    if entry.0 != key {
        if entry.0.area != area {
            entry.1.resize(area, None);
        }
        if entry.0.radii != radii || entry.0.glass != glass {
            entry.1.update_uniforms(uniforms());
        }
        entry.0 = key;
    }
    entry.2 = now;
    Some(GlassRimElement(entry.1.clone()))
}

/// The lit stroke of one glass surface. Push it above the surface.
#[derive(Debug, Clone)]
pub struct GlassRimElement(PixelShaderElement);

impl Element for GlassRimElement {
    fn id(&self) -> &Id {
        self.0.id()
    }

    fn current_commit(&self) -> CommitCounter {
        self.0.current_commit()
    }

    fn src(&self) -> Rectangle<f64, Buffer> {
        self.0.src()
    }

    fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.0.geometry(scale)
    }

    fn alpha(&self) -> f32 {
        self.0.alpha()
    }

    fn kind(&self) -> Kind {
        self.0.kind()
    }
}

impl<R: Renderer + AsGlowRenderer> RenderElement<R> for GlassRimElement
where
    R::TextureId: Send + 'static,
{
    fn draw(
        &self,
        frame: &mut R::Frame<'_, '_>,
        src: Rectangle<f64, Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
        cache: Option<&UserDataMap>,
    ) -> Result<(), R::Error> {
        RenderElement::<GlowRenderer>::draw(
            &self.0,
            R::glow_frame_mut(frame),
            src,
            dst,
            damage,
            opaque_regions,
            cache,
        )
        .map_err(R::from_gles_error)
    }

    fn underlying_storage(&self, _renderer: &mut R) -> Option<UnderlyingStorage<'_>> {
        None
    }
}

const NOISE: f32 = 0.03;
const MAX_STEPS: usize = 15;

#[derive(Debug, Clone, Copy, PartialEq)]
struct BlurParameters {
    passes: usize,
    offset: f64,
    extended_radius: i32,
}

static BLUR_PARAMS: LazyLock<Vec<BlurParameters>> = LazyLock::new(|| {
    let mut params = Vec::new();

    let mut remaining_steps = MAX_STEPS as isize;
    let offsets = [
        // min offset, max offset, extended radius to avoid artifacts
        (1.0, 2.0, 10),
        (2.0, 3.0, 20),
        (2.0, 5.0, 50),
        (3.0, 8.0, 150),
    ];

    let sum = offsets.iter().map(|(min, max, _)| *max - *min).sum::<f64>();
    for (i, (min, max, extended_radius)) in offsets.into_iter().enumerate() {
        let mut iter_num = f64::ceil((max - min) / sum * (MAX_STEPS as f64)) as usize;
        remaining_steps -= iter_num as isize;

        if remaining_steps < 0 {
            iter_num = iter_num.saturating_add_signed(remaining_steps);
        }

        let diff = max - min;
        for j in 1..=iter_num {
            params.push(BlurParameters {
                passes: i + 1,
                offset: min + (diff / iter_num as f64) * j as f64,
                extended_radius,
            });
        }
    }

    trace!("Computed blur values: {:#?}", &params);
    params
});

#[derive(Debug, Clone)]
pub struct BlurShaders {
    down: GlesTexProgram,
    up: GlesTexProgram,
}

impl BlurShaders {
    pub fn compile(renderer: &mut GlesRenderer) -> Result<BlurShaders, GlesError> {
        let up = renderer.compile_custom_texture_shader(
            BLUR_UPSAMPLE_SHADER,
            &[
                UniformName::new("half_pixel", UniformType::_2f),
                UniformName::new("offset", UniformType::_1f),
            ],
        )?;
        let down = renderer.compile_custom_texture_shader(
            BLUR_DOWNSAMPLE_SHADER,
            &[
                UniformName::new("half_pixel", UniformType::_2f),
                UniformName::new("offset", UniformType::_1f),
            ],
        )?;

        Ok(BlurShaders { up, down })
    }

    pub fn get<R: AsGlowRenderer>(renderer: &R) -> Self {
        Borrow::<GlesRenderer>::borrow(renderer.glow_renderer())
            .egl_context()
            .user_data()
            .get::<BlurShaders>()
            .expect("Custom Shaders not initialized")
            .clone()
    }
}

type BlurTexture<T> = Mutex<Option<T>>;

#[derive(Debug)]
pub struct BlurState {
    pub id: Id,
    pub renderer_id: Option<ContextId<GlesTexture>>,
    pub src: Size<f64, Buffer>,
    pub offset: f64,
    pub passes: usize,
    pub region: Vec<Rectangle<i32, Logical>>,
    pub commit: CommitCounter,
}

unsafe impl Send for BlurState {}
unsafe impl Sync for BlurState {}

impl Default for BlurState {
    fn default() -> Self {
        BlurState {
            id: Id::new(),
            renderer_id: None,
            src: Size::new(0., 0.),
            offset: 0.,
            passes: 0,
            region: Vec::new(),
            commit: CommitCounter::default(),
        }
    }
}

pub struct BlurElement {
    id: Id,
    commit: CommitCounter,
    src: Size<f64, Buffer>,
    extended_offset: Point<f64, Logical>,
    geometry: Rectangle<f64, Logical>,
    scaling_shaders: BlurShaders,
    render_shader: GlesTexProgram,
    region: Vec<Rectangle<i32, Logical>>,
    offset: f64,
    passes: usize,
    uniforms: Vec<Uniform<'static>>,
    rim: Option<GlassRimElement>,
}

impl BlurElement {
    /// The lit stroke for a glass surface, to push above the surface itself.
    /// `None` when glass is off or the stroke is turned down to nothing.
    pub fn take_rim(&mut self) -> Option<GlassRimElement> {
        self.rim.take()
    }

    pub fn from_state<R: ImportAll + AsGlowRenderer>(
        renderer: &mut R,
        state: &mut BlurState,
        geometry: Rectangle<f64, Logical>,
        output_scale: f64,
        radii: [u8; 4],
        strength: usize,
        glass: bool,
    ) -> Result<Option<Self>, R::Error> {
        let region = vec![Rectangle::from_size(geometry.size.to_i32_round())];

        Self::internal(
            renderer,
            state,
            geometry,
            &region,
            output_scale,
            radii,
            strength,
            glass,
        )
    }

    /// Glass behind a whole window that a force rule covers.
    pub fn forced<R: ImportAll + AsGlowRenderer>(
        renderer: &mut R,
        user_data: &UserDataMap,
        geometry: Rectangle<f64, Logical>,
        output_scale: f64,
        radii: [u8; 4],
        strength: usize,
    ) -> Result<Option<Self>, R::Error> {
        let state = user_data.get_or_insert_threadsafe(ForcedBlurState::default);
        let region = vec![Rectangle::from_size(geometry.size.to_i32_round())];
        Self::internal(
            renderer,
            &mut state.0.lock().unwrap(),
            geometry,
            &region,
            output_scale,
            radii,
            strength,
            true,
        )
    }

    pub fn from_surface<R: ImportAll + AsGlowRenderer>(
        renderer: &mut R,
        states: &SurfaceData,
        geometry: Rectangle<f64, Logical>,
        output_scale: f64,
        radii: [u8; 4],
        strength: usize,
    ) -> Result<Option<Self>, R::Error> {
        let mut blur_region_state = states.cached_state.get::<ComputedBlurRegionCachedState>();
        let Some(region) = blur_region_state.current().blur_region.as_ref() else {
            return Ok(None);
        };

        let state = states
            .data_map
            .get_or_insert_threadsafe::<Mutex<BlurState>, _>(Default::default);

        // Glass takes its shape from the area the client asked to have
        // blurred, not the whole surface. The dock's surface is wider than the
        // dock and stays mapped while it's hidden, so glass on the surface
        // bounds would leave an empty outlined shape behind. Frost never
        // showed this because it only fills the region.
        if liquid_glass().is_some() {
            let Some((glass_geometry, glass_region)) = glass_shape(geometry, region) else {
                return Ok(None);
            };
            return Self::internal(
                renderer,
                &mut state.lock().unwrap(),
                glass_geometry,
                &glass_region,
                output_scale,
                radii,
                strength,
                true,
            );
        }

        Self::internal(
            renderer,
            &mut state.lock().unwrap(),
            geometry,
            region,
            output_scale,
            radii,
            strength,
            true,
        )
    }

    /// `glass` asks for liquid glass when the setting is on. The full-screen
    /// scrolling backdrop passes false, since its edges are the screen's.
    #[allow(clippy::too_many_arguments)]
    pub fn internal<R: ImportAll + AsGlowRenderer>(
        renderer: &mut R,
        state: &mut BlurState,
        geometry: Rectangle<f64, Logical>,
        region: &Vec<Rectangle<i32, Logical>>,
        output_scale: f64,
        radii: [u8; 4],
        strength: usize,
        glass: bool,
    ) -> Result<Option<Self>, R::Error> {
        let glass = if glass { liquid_glass() } else { None };
        // Glass sets its own blur, and 0 there means clear glass rather than
        // no effect at all.
        let strength = glass.map_or(strength, |g| g.blur);
        if (strength == 0 && glass.is_none()) || geometry.size.w == 0. || geometry.size.h == 0. {
            return Ok(None);
        }
        let (offset, passes) = if strength == 0 {
            (0.0, 0)
        } else {
            let params = &BLUR_PARAMS[strength.min(MAX_STEPS - 1)];
            (params.offset, params.passes)
        };

        let geo = geometry.to_physical_precise_round(output_scale);
        let mut extended_geo = geo;
        let mut radius = BLUR_PARAMS[(strength + 2).min(MAX_STEPS - 1)].extended_radius as f64;
        if glass.is_some() {
            // Capture far enough past the edge for the full refraction pull.
            radius = radius.max((GLASS_MARGIN * output_scale).ceil());
        }
        extended_geo.loc -= Point::<f64, Physical>::new(radius, radius);
        extended_geo.size += Size::<f64, Physical>::new(radius, radius).upscale(2.);

        // compute input_to_geo so that it crops the extended capture radius
        let geo_scale = {
            let Scale { x, y } = geo.size / extended_geo.size;
            Affine2::from_scale(Vec2::new(x as f32, y as f32)).inverse()
        };
        let geo_translation = {
            let offset = geo.loc - extended_geo.loc;
            Affine2::from_translation(-Vec2::new(
                (offset.x / extended_geo.size.w) as f32,
                (offset.y / extended_geo.size.h) as f32,
            ))
        };
        let input_to_geo = Mat3::from(geo_scale * geo_translation);

        let mut uniforms = vec![
            Uniform::new("geo_size", (geometry.size.w as f32, geometry.size.h as f32)),
            Uniform::new(
                "corner_radius",
                [
                    radii[0] as f32,
                    radii[1] as f32,
                    radii[2] as f32,
                    radii[3] as f32,
                ],
            ),
            Uniform::new(
                "input_to_geo",
                UniformValue::Matrix3x3 {
                    matrices: vec![*AsRef::<[f32; 9]>::as_ref(&input_to_geo)],
                    transpose: false,
                },
            ),
            Uniform::new("noise", UniformValue::_1f(NOISE)),
        ];
        let mut rim = None;
        if let Some(glass) = glass {
            // Keep the pull inside the captured margin past the surface.
            let margin = (radius / output_scale) as f32;
            uniforms.retain(|u| u.name != "noise");
            uniforms.extend([
                Uniform::new("noise", UniformValue::_1f(glass.grain)),
                Uniform::new("bezel", UniformValue::_1f(glass.bezel)),
                Uniform::new(
                    "refraction",
                    UniformValue::_1f(glass.refraction.min(margin)),
                ),
                Uniform::new("chromatic", UniformValue::_1f(glass.chromatic)),
                Uniform::new("saturation", UniformValue::_1f(glass.saturation)),
                Uniform::new("brightness", UniformValue::_1f(glass.brightness)),
                Uniform::new("contrast", UniformValue::_1f(glass.contrast)),
                Uniform::new("falloff", UniformValue::_1f(glass.falloff)),
            ]);
            rim = rim_element(renderer, &state.id, geometry.to_i32_round(), radii, glass);
        }

        let geometry = extended_geo.to_logical(output_scale);
        let extended_offset = Point::<f64, Physical>::new(radius, radius).to_logical(output_scale);

        let renderer_id = renderer.glow_renderer().context_id();
        let src = geometry.size.to_buffer(output_scale, Transform::Normal);

        let dirty = !(state
            .renderer_id
            .as_ref()
            .is_some_and(|id| id == &renderer_id)
            && state.offset == offset
            && state.passes == passes
            && &state.region == region
            && state.src == src);

        state.renderer_id = Some(renderer_id);
        state.offset = offset;
        state.passes = passes;
        state.region = region.clone();
        state.src = src;
        if dirty {
            state.commit.increment();
        }

        Ok(Some(BlurElement {
            id: state.id.clone(),
            commit: state.commit,
            src,
            geometry,
            extended_offset,
            scaling_shaders: BlurShaders::get(renderer),
            render_shader: if glass.is_some() {
                LiquidGlassShader::get(renderer)
            } else {
                ClippingShader::get(renderer)
            },
            offset: state.offset,
            passes: state.passes,
            rim,
            region: region
                .iter()
                .cloned()
                .map(|mut rect| {
                    rect.loc += extended_offset.to_i32_round();
                    rect
                })
                .collect(),
            uniforms,
        }))
    }
}

impl Element for BlurElement {
    fn id(&self) -> &Id {
        &self.id
    }

    fn current_commit(&self) -> CommitCounter {
        self.commit
    }

    fn src(&self) -> Rectangle<f64, Buffer> {
        Rectangle::from_size(self.src)
    }

    fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.geometry.to_physical_precise_round(scale)
    }

    fn transform(&self) -> Transform {
        Transform::Normal
    }

    fn damage_since(
        &self,
        scale: Scale<f64>,
        commit: Option<CommitCounter>,
    ) -> DamageSet<i32, Physical> {
        if self.commit.distance(commit).is_none_or(|d| d > 0) {
            DamageSet::from_slice(&[Rectangle::new(
                self.extended_offset.to_physical_precise_round(scale),
                self.geometry.size.to_physical_precise_round(scale)
                    - self
                        .extended_offset
                        .to_size()
                        .upscale(2.)
                        .to_physical_precise_round(scale),
            )])
        } else {
            DamageSet::default()
        }
    }

    fn alpha(&self) -> f32 {
        1.0
    }

    fn kind(&self) -> Kind {
        Kind::default()
    }

    fn is_framebuffer_effect(&self) -> bool {
        true
    }
}

impl<R: Renderer + AsGlowRenderer> RenderElement<R> for BlurElement
where
    R::TextureId: Send + 'static,
{
    fn capture_framebuffer(
        &self,
        frame: &mut <R>::Frame<'_, '_>,
        src: Rectangle<f64, Buffer>,
        dst: Rectangle<i32, Physical>,
        cache: &UserDataMap,
    ) -> Result<(), <R>::Error> {
        let transform = frame.transformation();
        let tex_size = self.src.to_i32_round();
        let glow_frame = <R as AsGlowRenderer>::glow_frame_mut(frame);
        let gles_frame = BorrowMut::<GlesFrame<'_, '_>>::borrow_mut(glow_frame);
        let mut renderer = gles_frame.renderer();

        let texture_ref = cache.get_or_insert_threadsafe(BlurTexture::<R::TextureId>::default);
        let mut texture_entry = texture_ref.lock().unwrap();
        if texture_entry.as_ref().is_some_and(|tex| {
            tex.size() != tex_size
                || R::tex_to_gl(
                    &renderer.as_ref().context_id(),
                    texture_entry.as_ref().unwrap(),
                )
                .is_none()
        }) {
            texture_entry.take();
        }
        if texture_entry.is_none() {
            let gl_texture = renderer
                .as_mut()
                .create_buffer(Fourcc::Abgr8888, tex_size)
                .map_err(R::from_gles_error)?;
            *texture_entry = Some(R::tex_from_gl(&renderer.as_ref().context_id(), gl_texture));
        }

        let mut texture = R::tex_to_gl(
            &renderer.as_ref().context_id(),
            texture_entry.as_ref().unwrap(),
        )
        .unwrap();
        let mut off_texture = renderer
            .as_mut()
            .create_buffer(Fourcc::Abgr8888, tex_size)
            .map_err(R::from_gles_error)?;
        std::mem::drop(renderer);

        let sync = blit_from_active_fb(gles_frame, src, dst, transform, &mut texture)
            .map_err(R::from_gles_error)?;
        gles_frame.wait(&sync).map_err(R::from_gles_error)?;

        let mut textures = [&mut texture, &mut off_texture];
        render_blur(
            gles_frame.renderer().as_mut(),
            &self.scaling_shaders,
            &mut textures,
            self.offset,
            self.passes,
        )
        .map_err(R::from_gles_error)?;

        Ok(())
    }

    fn draw(
        &self,
        frame: &mut R::Frame<'_, '_>,
        src: Rectangle<f64, Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
        cache: Option<&UserDataMap>,
    ) -> Result<(), R::Error> {
        let src_to_geo = self.geometry.size / self.src;
        let src_log = src
            .upscale(src_to_geo)
            .to_logical(1., Transform::Normal, &Size::default());
        let scale = dst.size.to_f64() / src_log.size;

        let damage = self
            .region
            .iter()
            .flat_map(|rect| {
                let mut rect = rect.to_f64().intersection(src_log)?;
                rect.loc -= src_log.loc;
                Some(rect.to_physical_precise_round(scale))
            })
            .flat_map(|rect| damage.iter().flat_map(move |r| r.intersection(rect)))
            .collect::<Vec<_>>();
        let cache = cache.expect("Framebuffer element without cache?");
        let Some(texture) = cache.get::<BlurTexture<R::TextureId>>() else {
            return Err(R::from_gles_error(GlesError::BlitError));
        };
        let texture_ref = texture.lock().unwrap();

        if let Some(tex) = texture_ref.as_ref() {
            BorrowMut::<GlesFrame>::borrow_mut(<R as AsGlowRenderer>::glow_frame_mut(frame))
                .override_default_tex_program(self.render_shader.clone(), self.uniforms.clone());
            frame.render_texture_from_to(
                tex,
                src,
                dst,
                &damage,
                opaque_regions,
                Transform::Normal,
                1.0,
            )?;
            BorrowMut::<GlesFrame>::borrow_mut(<R as AsGlowRenderer>::glow_frame_mut(frame))
                .clear_tex_program_override();
        }
        Ok(())
    }
}

fn blit_from_active_fb(
    frame: &mut GlesFrame<'_, '_>,
    src: Rectangle<f64, Buffer>,
    dst: Rectangle<i32, Physical>,
    transform: Transform,
    to_texture: &mut GlesTexture,
) -> Result<SyncPoint, GlesError> {
    let tex_size = to_texture.size();
    let tex_size_phys = tex_size.to_logical(1, Transform::Normal).to_physical(1);
    let fb_size = frame.output_size();

    let mut renderer = frame.renderer();
    let mut fb = renderer.as_mut().bind(to_texture)?;
    let sync = {
        let mut subframe = renderer
            .as_mut()
            .render(&mut fb, tex_size_phys, Transform::Normal)?;
        subframe.clear(
            Color32F::TRANSPARENT,
            &[Rectangle::from_size(tex_size_phys)],
        )?;
        subframe.finish()?
    };

    if transform != Transform::Normal {
        // We need to copy to a temporary texture to do an actual
        // render pass with `render_texture_from_to` to do the rotation.
        // dst is in screen space, but we just want to do a 1:1 copy in
        // buffer space from dst of the current fb, so we need to undo any
        // transforms for the blit.
        let dst_phys = transform.transform_rect_in(dst, &fb_size);
        let dst_buffer = dst_phys
            .to_logical(1)
            .to_buffer(1, Transform::Normal, &Size::default());
        let mut tmp_texture = renderer
            .as_mut()
            .create_buffer(Fourcc::Abgr8888, dst_buffer.size)?;
        let mut fb_tmp = renderer.as_mut().bind(&mut tmp_texture)?;
        std::mem::drop(renderer);
        frame.wait(&sync)?;

        let sync = frame.blit_to(
            &mut fb_tmp,
            dst_phys,
            Rectangle::from_size(dst_phys.size),
            TextureFilter::Linear,
        )?;
        frame.wait(&sync)?;
        std::mem::drop(fb_tmp);

        // now we bind the target texture with `Transform::Normal`
        // and render the temporary texture with inverse transform
        // into src.
        let mut renderer = frame.renderer();
        let mut frame = renderer
            .as_mut()
            .render(&mut fb, tex_size_phys, Transform::Normal)?;
        frame.wait(&sync)?;
        Frame::render_texture_from_to(
            &mut frame,
            &tmp_texture,
            Rectangle::from_size(dst_buffer.size.to_f64()),
            src.to_logical(1., Transform::Normal, &Size::default())
                .to_physical(1.)
                .to_i32_round(),
            &[Rectangle::from_size(dst.size)],
            &[Rectangle::from_size(dst.size)],
            transform.invert(),
            1.0,
        )?;
        std::mem::drop(tmp_texture);
        frame.finish()
    } else {
        std::mem::drop(renderer);
        frame.wait(&sync)?;
        frame.blit_to(
            &mut fb,
            dst,
            src.to_logical(1., Transform::Normal, &Size::default())
                .to_physical(1.)
                .to_i32_round(),
            TextureFilter::Linear,
        )
    }
}

fn render_blur(
    renderer: &mut GlesRenderer,
    shaders: &BlurShaders,
    textures: &mut [&mut GlesTexture; 2],
    offset: f64,
    passes: usize,
) -> Result<(), GlesError> {
    for i in 0..passes {
        let tex_size = textures[0].size();
        let [src_tex, target_tex] = textures;
        let mut fb = renderer.bind(*target_tex)?;

        let adjusted_tex_size = tex_size.downscale(1 << i);
        let target_tex_size = tex_size
            .downscale(1 << (i + 1))
            .to_logical(1, Transform::Normal)
            .to_physical(1);
        let half_pixel = [
            0.5 / (adjusted_tex_size.w as f32),
            0.5 / (adjusted_tex_size.h as f32),
        ];

        let mut frame = renderer.render(
            &mut fb,
            tex_size.to_logical(1, Transform::Normal).to_physical(1),
            Transform::Normal,
        )?;
        frame.clear(
            Color32F::new(0., 0., 0., 0.),
            &[Rectangle::from_size(
                tex_size.to_logical(1, Transform::Normal).to_physical(1),
            )],
        )?;
        frame.with_context(|gl| unsafe {
            gl.TexParameteri(
                ffi::TEXTURE_2D,
                ffi::TEXTURE_WRAP_S,
                ffi::CLAMP_TO_EDGE as i32,
            );
            gl.TexParameteri(
                ffi::TEXTURE_2D,
                ffi::TEXTURE_WRAP_T,
                ffi::CLAMP_TO_EDGE as i32,
            );
        })?;
        frame.render_texture_from_to(
            src_tex,
            Rectangle::from_size(adjusted_tex_size.to_f64()),
            Rectangle::from_size(target_tex_size),
            &[Rectangle::from_size(target_tex_size)],
            &[Rectangle::from_size(target_tex_size)],
            Transform::Normal,
            1.0,
            Some(&shaders.down),
            &[
                Uniform::new("half_pixel", half_pixel),
                Uniform::new("offset", (offset / (1 << i) as f64) as f32),
            ],
        )?;
        frame.with_context(|gl| unsafe {
            gl.TexParameteri(ffi::TEXTURE_2D, ffi::TEXTURE_WRAP_S, ffi::REPEAT as i32);
            gl.TexParameteri(ffi::TEXTURE_2D, ffi::TEXTURE_WRAP_T, ffi::REPEAT as i32);
        })?;
        let sync = frame.finish()?;
        std::mem::drop(fb);
        renderer.wait(&sync)?;

        textures.swap(0, 1);
    }

    for i in 0..passes {
        let tex_size = textures[0].size();
        let [src_tex, target_tex] = textures;
        let mut fb = renderer.bind(*target_tex)?;

        let adjusted_tex_size = tex_size.downscale(1 << (passes - i));
        let target_tex_size = tex_size
            .downscale(1 << (passes - i - 1))
            .to_logical(1, Transform::Normal)
            .to_physical(1);
        let half_pixel = [
            0.5 / (adjusted_tex_size.w as f32),
            0.5 / (adjusted_tex_size.h as f32),
        ];

        let mut frame = renderer.render(
            &mut fb,
            tex_size.to_logical(1, Transform::Normal).to_physical(1),
            Transform::Normal,
        )?;
        frame.clear(
            Color32F::new(0., 0., 0., 0.),
            &[Rectangle::from_size(
                tex_size.to_logical(1, Transform::Normal).to_physical(1),
            )],
        )?;
        frame.with_context(|gl| unsafe {
            gl.TexParameteri(
                ffi::TEXTURE_2D,
                ffi::TEXTURE_WRAP_S,
                ffi::CLAMP_TO_EDGE as i32,
            );
            gl.TexParameteri(
                ffi::TEXTURE_2D,
                ffi::TEXTURE_WRAP_T,
                ffi::CLAMP_TO_EDGE as i32,
            );
        })?;
        frame.render_texture_from_to(
            src_tex,
            Rectangle::from_size(adjusted_tex_size.to_f64()),
            Rectangle::from_size(target_tex_size),
            &[Rectangle::from_size(target_tex_size)],
            &[Rectangle::from_size(target_tex_size)],
            Transform::Normal,
            1.0,
            Some(&shaders.up),
            &[
                Uniform::new("half_pixel", half_pixel),
                Uniform::new("offset", (offset / (1 << (passes - i)) as f64) as f32),
            ],
        )?;
        frame.with_context(|gl| unsafe {
            gl.TexParameteri(ffi::TEXTURE_2D, ffi::TEXTURE_WRAP_S, ffi::REPEAT as i32);
            gl.TexParameteri(ffi::TEXTURE_2D, ffi::TEXTURE_WRAP_T, ffi::REPEAT as i32);
        })?;
        let sync = frame.finish()?;
        std::mem::drop(fb);
        renderer.wait(&sync)?;

        textures.swap(0, 1);
    }

    // textures always end up the right way around with `self.texture` containing our final render,
    // since we render PASSES * 2 (downscale and upscale), so the number of swaps is always even.
    Ok(())
}
