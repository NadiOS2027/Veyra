//! GPU visual effects for `veyra-compositor`:
//! - Dual-Kawase real-time backdrop blur (`BackdropBlurTargets` + `frosted_layer_program`)
//! - Antialiased rounded-corner window clipping (`rounded_window_program` + `RoundedSurfaceRenderElement`)
//! - Antialiased rounded focus/tile borders (`rounded_border_program`)

use std::{ffi::CString, sync::OnceLock};

use smithay::{
    backend::renderer::{
        Color32F, Texture,
        element::{
            Element, Id, Kind, RenderElement, UnderlyingStorage,
            surface::{WaylandSurfaceRenderElement, WaylandSurfaceTexture},
        },
        gles::{
            GlesError, GlesFrame, GlesPixelProgram, GlesRenderer, GlesTexProgram, GlesTexture,
            Uniform, UniformName, UniformType, ffi, link_program,
        },
        utils::{CommitCounter, DamageSet, OpaqueRegions},
    },
    utils::{Buffer as BufferCoord, Logical, Physical, Point, Rectangle, Scale, Size, Transform},
};

const KAWASE_VERT_SRC: &str = r#"#version 100
attribute vec2 a_pos;
varying vec2 v_uv;
void main() {
    v_uv = a_pos * 0.5 + 0.5;
    gl_Position = vec4(a_pos, 0.0, 1.0);
}
"#;

const KAWASE_DOWN_FRAG_SRC: &str = r#"#version 100
precision mediump float;
uniform sampler2D u_tex;
uniform vec2 u_halfpixel;
uniform float u_offset;
varying vec2 v_uv;
void main() {
    vec4 sum = texture2D(u_tex, v_uv) * 4.0;
    sum += texture2D(u_tex, v_uv - u_halfpixel * u_offset);
    sum += texture2D(u_tex, v_uv + u_halfpixel * u_offset);
    sum += texture2D(u_tex, v_uv + vec2(u_halfpixel.x, -u_halfpixel.y) * u_offset);
    sum += texture2D(u_tex, v_uv - vec2(u_halfpixel.x, -u_halfpixel.y) * u_offset);
    gl_FragColor = vec4((sum / 8.0).rgb, 1.0);
}
"#;

const KAWASE_UP_FRAG_SRC: &str = r#"#version 100
precision mediump float;
uniform sampler2D u_tex;
uniform vec2 u_halfpixel;
uniform float u_offset;
varying vec2 v_uv;
void main() {
    vec2 hp = u_halfpixel * u_offset;
    vec4 sum = texture2D(u_tex, v_uv + vec2(-hp.x * 2.0, 0.0));
    sum += texture2D(u_tex, v_uv + vec2(-hp.x, hp.y)) * 2.0;
    sum += texture2D(u_tex, v_uv + vec2(0.0, hp.y * 2.0));
    sum += texture2D(u_tex, v_uv + vec2(hp.x, hp.y)) * 2.0;
    sum += texture2D(u_tex, v_uv + vec2(hp.x * 2.0, 0.0));
    sum += texture2D(u_tex, v_uv + vec2(hp.x, -hp.y)) * 2.0;
    sum += texture2D(u_tex, v_uv + vec2(0.0, -hp.y * 2.0));
    sum += texture2D(u_tex, v_uv + vec2(-hp.x, -hp.y)) * 2.0;
    gl_FragColor = vec4((sum / 12.0).rgb, 1.0);
}
"#;

const ROUNDED_WINDOW_FRAG_SRC: &str = r#"#version 100

//_DEFINES_

#if defined(EXTERNAL)
#extension GL_OES_EGL_image_external : require
#endif

precision highp float;
#if defined(EXTERNAL)
uniform samplerExternalOES tex;
#else
uniform sampler2D tex;
#endif

uniform float alpha;
uniform vec2 u_uv_min;
uniform vec2 u_uv_size;
uniform vec2 u_surf_offset;
uniform vec2 u_surf_size;
uniform vec2 u_win_half;
uniform float u_radius;
varying vec2 v_coords;

#if defined(DEBUG_FLAGS)
uniform float tint;
#endif

void main() {
    vec4 color = texture2D(tex, v_coords);
#if defined(NO_ALPHA)
    color = vec4(color.rgb, 1.0) * alpha;
#else
    color = color * alpha;
#endif

    vec2 norm_uv = clamp((v_coords - u_uv_min) / u_uv_size, 0.0, 1.0);
    vec2 pos_in_win = u_surf_offset + norm_uv * u_surf_size;
    vec2 p = pos_in_win - u_win_half;
    float r = min(u_radius, min(u_win_half.x, u_win_half.y));
    vec2 b = max(u_win_half - vec2(r), vec2(0.0));
    vec2 q = abs(p) - b;
    float dist = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
    float corner_alpha = 1.0;
    if (r > 0.0) {
        vec2 grad = (q.x > 0.0 && q.y > 0.0)
            ? normalize(q)
            : ((q.x > q.y) ? vec2(1.0, 0.0) : vec2(0.0, 1.0));
        float half_fw = 0.5 * (abs(grad.x) + abs(grad.y));
        corner_alpha = clamp((half_fw - dist) / (2.0 * half_fw), 0.0, 1.0);
    } else {
        corner_alpha = clamp(0.5 - dist, 0.0, 1.0);
    }
    color *= corner_alpha;

#if defined(DEBUG_FLAGS)
    if (tint == 1.0)
        color = vec4(0.0, 0.2, 0.0, 0.2) + color * 0.8;
#endif

    gl_FragColor = color;
}
"#;

const ROUNDED_BORDER_FRAG_SRC: &str = r#"precision highp float;
uniform vec2 size;
uniform float alpha;
uniform vec2 u_win_offset;
uniform vec2 u_win_half;
uniform float u_radius;
uniform float u_thickness;
uniform vec4 u_color;
varying vec2 v_coords;

#if defined(DEBUG_FLAGS)
uniform float tint;
#endif

void main() {
    vec2 pos_in_quad = v_coords * size;
    vec2 pos_in_win = pos_in_quad - u_win_offset;
    vec2 p = pos_in_win - u_win_half;
    float r = min(u_radius, min(u_win_half.x, u_win_half.y));
    vec2 b = max(u_win_half - vec2(r), vec2(0.0));
    vec2 q = abs(p) - b;
    float dist = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
    vec2 grad = (q.x > 0.0 && q.y > 0.0)
        ? normalize(q)
        : ((q.x > q.y) ? vec2(1.0, 0.0) : vec2(0.0, 1.0));
    float half_fw = 0.5 * (abs(grad.x) + abs(grad.y));

    float outer_dist = dist - u_thickness;
    float outer_cov = clamp((half_fw - outer_dist) / (2.0 * half_fw), 0.0, 1.0);
    float inner_cov = clamp((half_fw + (dist + 0.75)) / (2.0 * half_fw), 0.0, 1.0);
    float ring = outer_cov * inner_cov;

    vec4 col = vec4(u_color.rgb * u_color.a, u_color.a) * ring * alpha;

#if defined(DEBUG_FLAGS)
    if (tint == 1.0)
        col = vec4(0.0, 0.2, 0.0, 0.2) + col * 0.8;
#endif

    gl_FragColor = col;
}
"#;

const FROSTED_LAYER_FRAG_SRC: &str = r#"#version 100

//_DEFINES_

#if defined(EXTERNAL)
#extension GL_OES_EGL_image_external : require
#endif

precision highp float;
#if defined(EXTERNAL)
uniform samplerExternalOES tex;
#else
uniform sampler2D tex;
#endif

uniform sampler2D u_blur_tex;
uniform float alpha;
uniform vec2 u_uv_min;
uniform vec2 u_uv_size;
uniform vec2 u_dst_origin;
uniform vec2 u_dst_size;
uniform vec2 u_output_size;
uniform float u_ignore_alpha;
varying vec2 v_coords;

#if defined(DEBUG_FLAGS)
uniform float tint;
#endif

void main() {
    vec4 layer = texture2D(tex, v_coords);
#if defined(NO_ALPHA)
    layer = vec4(layer.rgb, 1.0);
#endif

    vec2 norm_uv = clamp((v_coords - u_uv_min) / u_uv_size, 0.0, 1.0);
    vec2 blur_uv = clamp((u_dst_origin + norm_uv * u_dst_size) / max(u_output_size, vec2(1.0)), 0.001, 0.999);
    vec3 bg_blur = texture2D(u_blur_tex, blur_uv).rgb;

    float ga = clamp(layer.a, 0.0, 1.0);
    float mask = smoothstep(max(0.0, u_ignore_alpha - 0.06), max(0.06, u_ignore_alpha), ga);
    vec4 frosted = vec4(layer.rgb + bg_blur * (1.0 - ga), 1.0);
    vec4 out_col = mix(layer, frosted, mask) * alpha;

#if defined(DEBUG_FLAGS)
    if (tint == 1.0)
        out_col = vec4(0.0, 0.2, 0.0, 0.2) + out_col * 0.8;
#endif

    gl_FragColor = out_col;
}
"#;

const FROSTED_ROUNDED_WINDOW_FRAG_SRC: &str = r#"#version 100

//_DEFINES_

#if defined(EXTERNAL)
#extension GL_OES_EGL_image_external : require
#endif

precision highp float;
#if defined(EXTERNAL)
uniform samplerExternalOES tex;
#else
uniform sampler2D tex;
#endif

uniform sampler2D u_blur_tex;
uniform float alpha;
uniform vec2 u_uv_min;
uniform vec2 u_uv_size;
uniform vec2 u_surf_offset;
uniform vec2 u_surf_size;
uniform vec2 u_win_half;
uniform float u_radius;
uniform vec2 u_dst_origin;
uniform vec2 u_dst_size;
uniform vec2 u_output_size;
uniform float u_ignore_alpha;
varying vec2 v_coords;

#if defined(DEBUG_FLAGS)
uniform float tint;
#endif

void main() {
    vec4 win = texture2D(tex, v_coords);
#if defined(NO_ALPHA)
    win = vec4(win.rgb, 1.0);
#endif

    vec2 norm_uv = clamp((v_coords - u_uv_min) / u_uv_size, 0.0, 1.0);
    vec2 pos_in_win = u_surf_offset + norm_uv * u_surf_size;
    vec2 p = pos_in_win - u_win_half;
    float r = min(u_radius, min(u_win_half.x, u_win_half.y));
    vec2 b = max(u_win_half - vec2(r), vec2(0.0));
    vec2 q = abs(p) - b;
    float dist = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
    float corner_alpha = 1.0;
    if (r > 0.0) {
        vec2 grad = (q.x > 0.0 && q.y > 0.0)
            ? normalize(q)
            : ((q.x > q.y) ? vec2(1.0, 0.0) : vec2(0.0, 1.0));
        float half_fw = 0.5 * (abs(grad.x) + abs(grad.y));
        corner_alpha = clamp((half_fw - dist) / (2.0 * half_fw), 0.0, 1.0);
    } else {
        corner_alpha = clamp(0.5 - dist, 0.0, 1.0);
    }

    vec2 blur_uv = clamp((u_dst_origin + norm_uv * u_dst_size) / max(u_output_size, vec2(1.0)), 0.001, 0.999);
    vec3 bg_blur = texture2D(u_blur_tex, blur_uv).rgb;

    float ga = clamp(win.a, 0.0, 1.0);
    float mask = smoothstep(max(0.0, u_ignore_alpha - 0.06), max(0.06, u_ignore_alpha), ga);
    vec4 frosted = vec4(win.rgb + bg_blur * (1.0 - ga), 1.0);
    vec4 out_col = mix(win, frosted, mask) * (alpha * corner_alpha);

#if defined(DEBUG_FLAGS)
    if (tint == 1.0)
        out_col = vec4(0.0, 0.2, 0.0, 0.2) + out_col * 0.8;
#endif

    gl_FragColor = out_col;
}
"#;

struct KawaseProgram {
    program: ffi::types::GLuint,
    attrib_pos: ffi::types::GLint,
    uniform_tex: ffi::types::GLint,
    uniform_halfpixel: ffi::types::GLint,
    uniform_offset: ffi::types::GLint,
}

impl KawaseProgram {
    unsafe fn compile(gl: &ffi::Gles2, frag_src: &str) -> Result<Self, GlesError> {
        // SAFETY: Caller holds an active EGL/GLES context on the current thread.
        let program = unsafe { link_program(gl, KAWASE_VERT_SRC, frag_src)? };
        let a_pos = CString::new("a_pos").expect("static uniform name");
        let u_tex = CString::new("u_tex").expect("static uniform name");
        let u_halfpixel = CString::new("u_halfpixel").expect("static uniform name");
        let u_offset = CString::new("u_offset").expect("static uniform name");
        let attrib_pos = unsafe { gl.GetAttribLocation(program, a_pos.as_ptr().cast()) };
        let uniform_tex = unsafe { gl.GetUniformLocation(program, u_tex.as_ptr().cast()) };
        let uniform_halfpixel =
            unsafe { gl.GetUniformLocation(program, u_halfpixel.as_ptr().cast()) };
        let uniform_offset = unsafe { gl.GetUniformLocation(program, u_offset.as_ptr().cast()) };
        Ok(Self {
            program,
            attrib_pos,
            uniform_tex,
            uniform_halfpixel,
            uniform_offset,
        })
    }
}

struct BlurLevel {
    tex: ffi::types::GLuint,
    fbo: ffi::types::GLuint,
    size: Size<i32, Physical>,
}

struct BackdropBlurPyramid {
    physical_size: Size<i32, Physical>,
    half: BlurLevel,
    quarter: BlurLevel,
    eighth: BlurLevel,
}

impl BackdropBlurPyramid {
    unsafe fn alloc_level(gl: &ffi::Gles2, w: i32, h: i32) -> Result<BlurLevel, GlesError> {
        let size = Size::from((w.max(1), h.max(1)));
        let mut tex: ffi::types::GLuint = 0;
        let mut fbo: ffi::types::GLuint = 0;
        unsafe {
            gl.GenTextures(1, &mut tex);
            gl.BindTexture(ffi::TEXTURE_2D, tex);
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
            gl.TexParameteri(ffi::TEXTURE_2D, ffi::TEXTURE_MIN_FILTER, ffi::LINEAR as i32);
            gl.TexParameteri(ffi::TEXTURE_2D, ffi::TEXTURE_MAG_FILTER, ffi::LINEAR as i32);
            gl.TexImage2D(
                ffi::TEXTURE_2D,
                0,
                ffi::RGBA as i32,
                size.w,
                size.h,
                0,
                ffi::RGBA,
                ffi::UNSIGNED_BYTE,
                std::ptr::null(),
            );
            gl.GenFramebuffers(1, &mut fbo);
            gl.BindFramebuffer(ffi::FRAMEBUFFER, fbo);
            gl.FramebufferTexture2D(
                ffi::FRAMEBUFFER,
                ffi::COLOR_ATTACHMENT0,
                ffi::TEXTURE_2D,
                tex,
                0,
            );
            gl.BindTexture(ffi::TEXTURE_2D, 0);
            gl.BindFramebuffer(ffi::FRAMEBUFFER, 0);
        }
        Ok(BlurLevel { tex, fbo, size })
    }

    unsafe fn new(gl: &ffi::Gles2, physical_size: Size<i32, Physical>) -> Result<Self, GlesError> {
        let half = unsafe { Self::alloc_level(gl, physical_size.w / 2, physical_size.h / 2)? };
        let quarter = unsafe { Self::alloc_level(gl, physical_size.w / 4, physical_size.h / 4)? };
        let eighth = unsafe { Self::alloc_level(gl, physical_size.w / 8, physical_size.h / 8)? };
        Ok(Self {
            physical_size,
            half,
            quarter,
            eighth,
        })
    }

    unsafe fn destroy(self, gl: &ffi::Gles2) {
        let fbos = [self.half.fbo, self.quarter.fbo, self.eighth.fbo];
        let texs = [self.half.tex, self.quarter.tex, self.eighth.tex];
        unsafe {
            gl.DeleteFramebuffers(3, fbos.as_ptr());
            gl.DeleteTextures(3, texs.as_ptr());
        }
    }
}

#[derive(Default)]
struct BlurPyramidSlot {
    pyramid: Option<BackdropBlurPyramid>,
    ready: bool,
    generation: usize,
}

impl BlurPyramidSlot {
    fn texture_id(&self) -> Option<u32> {
        if !self.ready {
            return None;
        }
        self.pyramid.as_ref().map(|p| p.half.tex)
    }

    fn has_valid_for(&self, physical_size: Size<i32, Physical>) -> bool {
        self.ready
            && self
                .pyramid
                .as_ref()
                .is_some_and(|p| p.physical_size == physical_size)
    }
}

/// Shared custom GLSL effect programs and Dual-Kawase backdrop blur pyramids.
pub struct VeyraEffectPipeline {
    pub rounded_window_program: GlesTexProgram,
    pub rounded_border_program: GlesPixelProgram,
    pub frosted_layer_program: GlesTexProgram,
    pub frosted_rounded_window_program: GlesTexProgram,
    kawase_down: KawaseProgram,
    kawase_up: KawaseProgram,
    quad_vbo: ffi::types::GLuint,
    shell_blur: BlurPyramidSlot,
    window_blur: BlurPyramidSlot,
}

impl VeyraEffectPipeline {
    /// Compile all compositor GLES2 effect programs against `renderer`.
    pub fn init(renderer: &mut GlesRenderer) -> Result<Self, GlesError> {
        let rounded_window_program = renderer.compile_custom_texture_shader(
            ROUNDED_WINDOW_FRAG_SRC,
            &[
                UniformName::new("u_uv_min", UniformType::_2f),
                UniformName::new("u_uv_size", UniformType::_2f),
                UniformName::new("u_surf_offset", UniformType::_2f),
                UniformName::new("u_surf_size", UniformType::_2f),
                UniformName::new("u_win_half", UniformType::_2f),
                UniformName::new("u_radius", UniformType::_1f),
            ],
        )?;
        let rounded_border_program = renderer.compile_custom_pixel_shader(
            ROUNDED_BORDER_FRAG_SRC,
            &[
                UniformName::new("u_win_offset", UniformType::_2f),
                UniformName::new("u_win_half", UniformType::_2f),
                UniformName::new("u_radius", UniformType::_1f),
                UniformName::new("u_thickness", UniformType::_1f),
                UniformName::new("u_color", UniformType::_4f),
            ],
        )?;
        let frosted_layer_program = renderer.compile_custom_texture_shader(
            FROSTED_LAYER_FRAG_SRC,
            &[
                UniformName::new("u_blur_tex", UniformType::_1i),
                UniformName::new("u_uv_min", UniformType::_2f),
                UniformName::new("u_uv_size", UniformType::_2f),
                UniformName::new("u_dst_origin", UniformType::_2f),
                UniformName::new("u_dst_size", UniformType::_2f),
                UniformName::new("u_output_size", UniformType::_2f),
                UniformName::new("u_ignore_alpha", UniformType::_1f),
            ],
        )?;
        let frosted_rounded_window_program = renderer.compile_custom_texture_shader(
            FROSTED_ROUNDED_WINDOW_FRAG_SRC,
            &[
                UniformName::new("u_blur_tex", UniformType::_1i),
                UniformName::new("u_uv_min", UniformType::_2f),
                UniformName::new("u_uv_size", UniformType::_2f),
                UniformName::new("u_surf_offset", UniformType::_2f),
                UniformName::new("u_surf_size", UniformType::_2f),
                UniformName::new("u_win_half", UniformType::_2f),
                UniformName::new("u_radius", UniformType::_1f),
                UniformName::new("u_dst_origin", UniformType::_2f),
                UniformName::new("u_dst_size", UniformType::_2f),
                UniformName::new("u_output_size", UniformType::_2f),
                UniformName::new("u_ignore_alpha", UniformType::_1f),
            ],
        )?;

        let (kawase_down, kawase_up, quad_vbo) = renderer.with_context(|gl| unsafe {
            let down = KawaseProgram::compile(gl, KAWASE_DOWN_FRAG_SRC)?;
            let up = KawaseProgram::compile(gl, KAWASE_UP_FRAG_SRC)?;
            let mut vbo: ffi::types::GLuint = 0;
            let quad: [f32; 8] = [-1.0, -1.0, 1.0, -1.0, -1.0, 1.0, 1.0, 1.0];
            gl.GenBuffers(1, &mut vbo);
            gl.BindBuffer(ffi::ARRAY_BUFFER, vbo);
            gl.BufferData(
                ffi::ARRAY_BUFFER,
                std::mem::size_of_val(&quad) as isize,
                quad.as_ptr().cast(),
                ffi::STATIC_DRAW,
            );
            gl.BindBuffer(ffi::ARRAY_BUFFER, 0);
            Ok::<_, GlesError>((down, up, vbo))
        })??;

        Ok(Self {
            rounded_window_program,
            rounded_border_program,
            frosted_layer_program,
            frosted_rounded_window_program,
            kawase_down,
            kawase_up,
            quad_vbo,
            shell_blur: BlurPyramidSlot::default(),
            window_blur: BlurPyramidSlot::default(),
        })
    }

    /// Mark both shell and window blur pyramids dirty (for output scale/policy transitions).
    pub fn invalidate_blur(&mut self) {
        self.shell_blur.ready = false;
        self.window_blur.ready = false;
    }

    /// Monotonically incremented whenever the shell Dual-Kawase blur pyramid contents change.
    pub fn blur_generation(&self) -> usize {
        self.shell_blur.generation
    }

    /// Texture handle for the current blurred shell backdrop (`None` if not yet built).
    pub fn blur_texture_id(&self) -> Option<u32> {
        self.shell_blur.texture_id()
    }

    /// Whether the shell blur pyramid matches `physical_size` and has valid blurred pixels.
    pub fn has_valid_blur_for(&self, physical_size: Size<i32, Physical>) -> bool {
        self.shell_blur.has_valid_for(physical_size)
    }

    /// Monotonically incremented whenever the window-backdrop blur pyramid contents change.
    pub fn window_blur_generation(&self) -> usize {
        self.window_blur.generation
    }

    /// Texture handle for the current blurred wallpaper backdrop behind translucent windows.
    pub fn window_blur_texture_id(&self) -> Option<u32> {
        self.window_blur.texture_id()
    }

    /// Whether the window blur pyramid matches `physical_size` and has valid blurred pixels.
    pub fn has_valid_window_blur_for(&self, physical_size: Size<i32, Physical>) -> bool {
        self.window_blur.has_valid_for(physical_size)
    }

    /// Re-run the 5-pass Dual-Kawase blur for `Top`/`Overlay` shell layers.
    pub fn update_blur(
        &mut self,
        renderer: &mut GlesRenderer,
        src_tex_id: u32,
        src_size: Size<i32, BufferCoord>,
        physical_size: Size<i32, Physical>,
    ) -> Result<(), GlesError> {
        update_blur_slot(
            &mut self.shell_blur,
            &self.kawase_down,
            &self.kawase_up,
            self.quad_vbo,
            renderer,
            src_tex_id,
            src_size,
            physical_size,
        )
    }

    /// Re-run the 5-pass Dual-Kawase blur for translucent XDG windows over wallpaper/bottom layers.
    pub fn update_window_blur(
        &mut self,
        renderer: &mut GlesRenderer,
        src_tex_id: u32,
        src_size: Size<i32, BufferCoord>,
        physical_size: Size<i32, Physical>,
    ) -> Result<(), GlesError> {
        update_blur_slot(
            &mut self.window_blur,
            &self.kawase_down,
            &self.kawase_up,
            self.quad_vbo,
            renderer,
            src_tex_id,
            src_size,
            physical_size,
        )
    }
}

#[allow(clippy::too_many_arguments)]
fn update_blur_slot(
    slot: &mut BlurPyramidSlot,
    kawase_down: &KawaseProgram,
    kawase_up: &KawaseProgram,
    quad_vbo: ffi::types::GLuint,
    renderer: &mut GlesRenderer,
    src_tex_id: u32,
    src_size: Size<i32, BufferCoord>,
    physical_size: Size<i32, Physical>,
) -> Result<(), GlesError> {
    if src_size.w <= 0 || src_size.h <= 0 || physical_size.w <= 0 || physical_size.h <= 0 {
        return Ok(());
    }

    let need_realloc = slot
        .pyramid
        .as_ref()
        .is_none_or(|p| p.physical_size != physical_size);
    let old_pyramid = if need_realloc {
        slot.ready = false;
        slot.pyramid.take()
    } else {
        None
    };

    let new_pyramid = renderer.with_context(|gl| unsafe {
        let mut prev_fbo: i32 = 0;
        let mut prev_prog: i32 = 0;
        let mut prev_vbo: i32 = 0;
        let mut prev_active_tex: i32 = 0;
        let mut prev_viewport: [i32; 4] = [0; 4];
        gl.GetIntegerv(ffi::FRAMEBUFFER_BINDING, &mut prev_fbo);
        gl.GetIntegerv(ffi::CURRENT_PROGRAM, &mut prev_prog);
        gl.GetIntegerv(ffi::ARRAY_BUFFER_BINDING, &mut prev_vbo);
        gl.GetIntegerv(ffi::ACTIVE_TEXTURE, &mut prev_active_tex);
        gl.GetIntegerv(ffi::VIEWPORT, prev_viewport.as_mut_ptr());
        let prev_scissor = gl.IsEnabled(ffi::SCISSOR_TEST) != 0;
        let prev_blend = gl.IsEnabled(ffi::BLEND) != 0;

        if let Some(old) = old_pyramid {
            old.destroy(gl);
        }

        let pyramid_ref = if let Some(ref existing) = slot.pyramid {
            existing
        } else {
            slot.pyramid = Some(BackdropBlurPyramid::new(gl, physical_size)?);
            slot.pyramid.as_ref().expect("allocated blur pyramid")
        };

        gl.Disable(ffi::SCISSOR_TEST);
        gl.Disable(ffi::BLEND);
        gl.ActiveTexture(ffi::TEXTURE0);
        gl.BindBuffer(ffi::ARRAY_BUFFER, quad_vbo);

        let run_pass = |prog: &KawaseProgram,
                        in_tex: u32,
                        in_w: i32,
                        in_h: i32,
                        dst: &BlurLevel,
                        offset: f32| {
            gl.BindFramebuffer(ffi::FRAMEBUFFER, dst.fbo);
            gl.Viewport(0, 0, dst.size.w, dst.size.h);
            gl.UseProgram(prog.program);
            gl.BindTexture(ffi::TEXTURE_2D, in_tex);
            gl.TexParameteri(ffi::TEXTURE_2D, ffi::TEXTURE_MIN_FILTER, ffi::LINEAR as i32);
            gl.TexParameteri(ffi::TEXTURE_2D, ffi::TEXTURE_MAG_FILTER, ffi::LINEAR as i32);
            gl.Uniform1i(prog.uniform_tex, 0);
            gl.Uniform2f(
                prog.uniform_halfpixel,
                0.5 / in_w.max(1) as f32,
                0.5 / in_h.max(1) as f32,
            );
            gl.Uniform1f(prog.uniform_offset, offset);
            gl.EnableVertexAttribArray(prog.attrib_pos as u32);
            gl.VertexAttribPointer(
                prog.attrib_pos as u32,
                2,
                ffi::FLOAT,
                ffi::FALSE,
                0,
                std::ptr::null(),
            );
            gl.DrawArrays(ffi::TRIANGLE_STRIP, 0, 4);
            gl.DisableVertexAttribArray(prog.attrib_pos as u32);
        };

        const KAWASE_OFFSET: f32 = 2.5;
        // 3 downsamples (src -> 1/2 -> 1/4 -> 1/8)
        run_pass(
            kawase_down,
            src_tex_id,
            src_size.w,
            src_size.h,
            &pyramid_ref.half,
            KAWASE_OFFSET,
        );
        run_pass(
            kawase_down,
            pyramid_ref.half.tex,
            pyramid_ref.half.size.w,
            pyramid_ref.half.size.h,
            &pyramid_ref.quarter,
            KAWASE_OFFSET,
        );
        run_pass(
            kawase_down,
            pyramid_ref.quarter.tex,
            pyramid_ref.quarter.size.w,
            pyramid_ref.quarter.size.h,
            &pyramid_ref.eighth,
            KAWASE_OFFSET,
        );

        // 2 upsamples (1/8 -> 1/4 -> 1/2)
        run_pass(
            kawase_up,
            pyramid_ref.eighth.tex,
            pyramid_ref.eighth.size.w,
            pyramid_ref.eighth.size.h,
            &pyramid_ref.quarter,
            KAWASE_OFFSET,
        );
        run_pass(
            kawase_up,
            pyramid_ref.quarter.tex,
            pyramid_ref.quarter.size.w,
            pyramid_ref.quarter.size.h,
            &pyramid_ref.half,
            KAWASE_OFFSET,
        );

        gl.BindTexture(ffi::TEXTURE_2D, 0);
        gl.BindBuffer(ffi::ARRAY_BUFFER, prev_vbo as u32);
        gl.UseProgram(prev_prog as u32);
        gl.BindFramebuffer(ffi::FRAMEBUFFER, prev_fbo as u32);
        gl.ActiveTexture(prev_active_tex as u32);
        gl.Viewport(
            prev_viewport[0],
            prev_viewport[1],
            prev_viewport[2],
            prev_viewport[3],
        );
        if prev_scissor {
            gl.Enable(ffi::SCISSOR_TEST);
        }
        if prev_blend {
            gl.Enable(ffi::BLEND);
        }
        Ok::<_, GlesError>(())
    })?;
    new_pyramid?;
    slot.ready = true;
    slot.generation = slot.generation.wrapping_add(1);
    Ok(())
}

/// Global cache for a `VeyraEffectPipeline` bound to a given `GlesRenderer` context.
/// Ensures `rounded_window_program` / `frosted_layer_program` are compiled only once per renderer.
pub fn ensure_effects_initialized<'a>(
    slot: &'a mut Option<VeyraEffectPipeline>,
    renderer: &mut GlesRenderer,
) -> Option<&'a mut VeyraEffectPipeline> {
    static WARNED_INIT_FAIL: OnceLock<()> = OnceLock::new();
    if slot.is_none() {
        match VeyraEffectPipeline::init(renderer) {
            Ok(pipe) => *slot = Some(pipe),
            Err(err) => {
                WARNED_INIT_FAIL.get_or_init(|| {
                    tracing::warn!(
                        ?err,
                        "Failed to initialize Veyra GPU effect shaders; falling back to unblurred/unclipped rendering"
                    );
                });
            }
        }
    }
    slot.as_mut()
}

/// Wayland toplevel/subsurface render element with antialiased SDF rounded corners
/// and optional centered scale-in opening animation.
#[derive(Debug)]
pub struct RoundedSurfaceRenderElement {
    pub inner: WaylandSurfaceRenderElement<GlesRenderer>,
    pub program: GlesTexProgram,
    pub window_rect_output_local: Rectangle<i32, Logical>,
    pub render_scale: f64,
    pub corner_radius_logical: f32,
    pub open_scale: f32,
    pub open_alpha: f32,
    pub anim_generation: u16,
}

impl RoundedSurfaceRenderElement {
    fn scaled_window_rect_phys(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        let base = self
            .window_rect_output_local
            .to_physical_precise_round(scale);
        scale_rect_about_point(base, rect_center_f64(base), f64::from(self.open_scale))
    }

    fn scaled_elem_rect_phys(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        let base = self.inner.geometry(scale);
        let win = self
            .window_rect_output_local
            .to_physical_precise_round(scale);
        scale_rect_about_point(base, rect_center_f64(win), f64::from(self.open_scale))
    }
}

impl Element for RoundedSurfaceRenderElement {
    fn id(&self) -> &Id {
        self.inner.id()
    }

    fn current_commit(&self) -> CommitCounter {
        pack_generation_commit(self.anim_generation, self.inner.current_commit())
    }

    fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.scaled_elem_rect_phys(scale)
    }

    fn transform(&self) -> Transform {
        self.inner.transform()
    }

    fn src(&self) -> Rectangle<f64, BufferCoord> {
        self.inner.src()
    }

    fn damage_since(
        &self,
        scale: Scale<f64>,
        commit: Option<CommitCounter>,
    ) -> DamageSet<i32, Physical> {
        if let Some((prev_gen, prev_inner)) = commit.and_then(unpack_generation_commit)
            && prev_gen == self.anim_generation
        {
            self.inner.damage_since(scale, Some(prev_inner))
        } else {
            DamageSet::from_slice(&[Rectangle::from_size(self.geometry(scale).size)])
        }
    }

    fn opaque_regions(&self, _scale: Scale<f64>) -> OpaqueRegions<i32, Physical> {
        // Rounded corners and open-fade animations expose underlying pixels at corners.
        OpaqueRegions::default()
    }

    fn alpha(&self) -> f32 {
        self.inner.alpha() * self.open_alpha
    }

    fn kind(&self) -> Kind {
        self.inner.kind()
    }

    fn location(&self, scale: Scale<f64>) -> Point<i32, Physical> {
        self.geometry(scale).loc
    }
}

impl RenderElement<GlesRenderer> for RoundedSurfaceRenderElement {
    fn draw(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        src: Rectangle<f64, BufferCoordsFallback>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
    ) -> Result<(), GlesError> {
        let effective_alpha = self.inner.alpha() * self.open_alpha;
        let scale = Scale::from(self.render_scale.max(0.5));
        let win_phys = self.scaled_window_rect_phys(scale);
        let radius_phys = self.corner_radius_logical * (self.render_scale as f32) * self.open_scale;

        match self.inner.texture() {
            WaylandSurfaceTexture::Texture(tex) => draw_clipped_texture(
                frame,
                tex,
                src,
                dst,
                damage,
                opaque_regions,
                self.inner.transform(),
                effective_alpha,
                &self.program,
                win_phys,
                radius_phys,
            ),
            WaylandSurfaceTexture::SolidColor(color) => {
                if let Some((cdst, cdmg)) = clip_solid_rect_and_damage(dst, damage, win_phys) {
                    frame.draw_solid(cdst, &cdmg, *color * effective_alpha)
                } else {
                    Ok(())
                }
            }
        }
    }

    fn underlying_storage(&self, renderer: &mut GlesRenderer) -> Option<UnderlyingStorage<'_>> {
        if self.corner_radius_logical > 0.0
            || (self.open_scale - 1.0).abs() > 1e-4
            || self.open_alpha < 0.999
        {
            None
        } else {
            self.inner.underlying_storage(renderer)
        }
    }
}

/// Concentric physical-coordinate rounded border element matching
/// [`RoundedSurfaceRenderElement`] and [`ClosingSurfaceRenderElement`].
#[derive(Debug, Clone)]
pub struct RoundedBorderRenderElement {
    pub id: Id,
    pub program: GlesPixelProgram,
    pub window_rect_output_local: Rectangle<i32, Logical>,
    pub render_scale: f64,
    pub corner_radius_logical: f32,
    pub thickness_logical: f32,
    pub color: [f32; 4],
    pub anim_scale: f32,
    pub anim_alpha: f32,
    pub commit: CommitCounter,
}

impl RoundedBorderRenderElement {
    fn scaled_window_rect_phys(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        let base = self
            .window_rect_output_local
            .to_physical_precise_round(scale);
        scale_rect_about_point(base, rect_center_f64(base), f64::from(self.anim_scale))
    }
}

impl Element for RoundedBorderRenderElement {
    fn id(&self) -> &Id {
        &self.id
    }

    fn current_commit(&self) -> CommitCounter {
        self.commit
    }

    fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        let win_phys = self.scaled_window_rect_phys(scale);
        let pad = (self.thickness_logical * (scale.x as f32) * self.anim_scale).ceil() as i32 + 2;
        Rectangle::new(
            (win_phys.loc.x - pad, win_phys.loc.y - pad).into(),
            (win_phys.size.w + pad * 2, win_phys.size.h + pad * 2).into(),
        )
    }

    fn src(&self) -> Rectangle<f64, BufferCoord> {
        let g = self.geometry(Scale::from(self.render_scale.max(0.5)));
        Rectangle::from_size((g.size.w as f64, g.size.h as f64).into())
    }

    fn damage_since(
        &self,
        scale: Scale<f64>,
        commit: Option<CommitCounter>,
    ) -> DamageSet<i32, Physical> {
        if commit == Some(self.commit) {
            DamageSet::default()
        } else {
            DamageSet::from_slice(&[Rectangle::from_size(self.geometry(scale).size)])
        }
    }

    fn opaque_regions(&self, _scale: Scale<f64>) -> OpaqueRegions<i32, Physical> {
        OpaqueRegions::default()
    }

    fn alpha(&self) -> f32 {
        self.anim_alpha
    }

    fn kind(&self) -> Kind {
        Kind::Unspecified
    }

    fn location(&self, scale: Scale<f64>) -> Point<i32, Physical> {
        self.geometry(scale).loc
    }
}

impl RenderElement<GlesRenderer> for RoundedBorderRenderElement {
    fn draw(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        _src: Rectangle<f64, BufferCoordsFallback>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        _opaque_regions: &[Rectangle<i32, Physical>],
    ) -> Result<(), GlesError> {
        let scale = Scale::from(self.render_scale.max(0.5));
        let win_phys = self.scaled_window_rect_phys(scale);
        let radius_phys = self.corner_radius_logical * (self.render_scale as f32) * self.anim_scale;
        let thickness_phys = self.thickness_logical * (self.render_scale as f32) * self.anim_scale;
        let win_offset = [
            (win_phys.loc.x - dst.loc.x) as f32,
            (win_phys.loc.y - dst.loc.y) as f32,
        ];
        let win_half = [
            (win_phys.size.w as f32 * 0.5).max(1.0),
            (win_phys.size.h as f32 * 0.5).max(1.0),
        ];
        let buf_size: Size<i32, BufferCoord> = (dst.size.w, dst.size.h).into();
        let quad_src = Rectangle::from_size((dst.size.w as f64, dst.size.h as f64).into());
        frame.render_pixel_shader_to(
            &self.program,
            quad_src,
            dst,
            buf_size,
            Some(damage),
            self.anim_alpha,
            &[
                Uniform::new("u_win_offset", win_offset),
                Uniform::new("u_win_half", win_half),
                Uniform::new("u_radius", radius_phys),
                Uniform::new("u_thickness", thickness_phys),
                Uniform::new("u_color", self.color),
            ],
        )
    }

    fn underlying_storage(&self, _renderer: &mut GlesRenderer) -> Option<UnderlyingStorage<'_>> {
        None
    }
}

/// Lightweight GPU snapshot of one Wayland surface for window close animations.
#[derive(Debug, Clone)]
pub enum CapturedTexture {
    Texture(GlesTexture),
    SolidColor(Color32F),
}

/// Snapshot surface render element used for smooth centered scale-out + fade closing animations.
#[derive(Debug)]
pub struct ClosingSurfaceRenderElement {
    pub id: Id,
    pub texture: CapturedTexture,
    pub program: GlesTexProgram,
    pub src: Rectangle<f64, BufferCoord>,
    pub transform: Transform,
    pub base_alpha: f32,
    pub elem_rect_output_local: Rectangle<f64, Logical>,
    pub window_rect_output_local: Rectangle<i32, Logical>,
    pub render_scale: f64,
    pub corner_radius_logical: f32,
    pub anim_scale: f32,
    pub anim_alpha: f32,
    pub anim_generation: u16,
}

impl ClosingSurfaceRenderElement {
    fn scaled_window_rect_phys(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        let base = self
            .window_rect_output_local
            .to_physical_precise_round(scale);
        scale_rect_about_point(base, rect_center_f64(base), f64::from(self.anim_scale))
    }

    fn scaled_elem_rect_phys(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        let base = rect_f64_to_phys(self.elem_rect_output_local, scale);
        let win = self
            .window_rect_output_local
            .to_physical_precise_round(scale);
        scale_rect_about_point(base, rect_center_f64(win), f64::from(self.anim_scale))
    }
}

impl Element for ClosingSurfaceRenderElement {
    fn id(&self) -> &Id {
        &self.id
    }

    fn current_commit(&self) -> CommitCounter {
        CommitCounter::from(self.anim_generation as usize)
    }

    fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.scaled_elem_rect_phys(scale)
    }

    fn transform(&self) -> Transform {
        self.transform
    }

    fn src(&self) -> Rectangle<f64, BufferCoord> {
        self.src
    }

    fn damage_since(
        &self,
        scale: Scale<f64>,
        commit: Option<CommitCounter>,
    ) -> DamageSet<i32, Physical> {
        if commit == Some(self.current_commit()) {
            DamageSet::default()
        } else {
            DamageSet::from_slice(&[Rectangle::from_size(self.geometry(scale).size)])
        }
    }

    fn opaque_regions(&self, _scale: Scale<f64>) -> OpaqueRegions<i32, Physical> {
        OpaqueRegions::default()
    }

    fn alpha(&self) -> f32 {
        self.base_alpha * self.anim_alpha
    }

    fn kind(&self) -> Kind {
        Kind::Unspecified
    }

    fn location(&self, scale: Scale<f64>) -> Point<i32, Physical> {
        self.geometry(scale).loc
    }
}

impl RenderElement<GlesRenderer> for ClosingSurfaceRenderElement {
    fn draw(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        src: Rectangle<f64, BufferCoordsFallback>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
    ) -> Result<(), GlesError> {
        let effective_alpha = self.base_alpha * self.anim_alpha;
        let scale = Scale::from(self.render_scale.max(0.5));
        let win_phys = self.scaled_window_rect_phys(scale);
        let radius_phys = self.corner_radius_logical * (self.render_scale as f32) * self.anim_scale;

        match &self.texture {
            CapturedTexture::Texture(tex) => draw_clipped_texture(
                frame,
                tex,
                src,
                dst,
                damage,
                opaque_regions,
                self.transform,
                effective_alpha,
                &self.program,
                win_phys,
                radius_phys,
            ),
            CapturedTexture::SolidColor(color) => {
                if let Some((cdst, cdmg)) = clip_solid_rect_and_damage(dst, damage, win_phys) {
                    frame.draw_solid(cdst, &cdmg, *color * effective_alpha)
                } else {
                    Ok(())
                }
            }
        }
    }

    fn underlying_storage(&self, _renderer: &mut GlesRenderer) -> Option<UnderlyingStorage<'_>> {
        None
    }
}

/// Layer-shell render element applying real-time frosted backdrop blur using `u_blur_tex`.
#[derive(Debug)]
pub struct FrostedLayerRenderElement {
    pub inner: WaylandSurfaceRenderElement<GlesRenderer>,
    pub program: GlesTexProgram,
    pub blur_tex_id: u32,
    pub output_physical_size: Size<i32, Physical>,
    pub ignore_alpha: f32,
    pub blur_generation: usize,
}

impl Element for FrostedLayerRenderElement {
    fn id(&self) -> &Id {
        self.inner.id()
    }

    fn current_commit(&self) -> CommitCounter {
        pack_generation_commit(self.blur_generation as u16, self.inner.current_commit())
    }

    fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.inner.geometry(scale)
    }

    fn transform(&self) -> Transform {
        self.inner.transform()
    }

    fn src(&self) -> Rectangle<f64, BufferCoord> {
        self.inner.src()
    }

    fn damage_since(
        &self,
        scale: Scale<f64>,
        commit: Option<CommitCounter>,
    ) -> DamageSet<i32, Physical> {
        if let Some((prev_gen, prev_inner)) = commit.and_then(unpack_generation_commit)
            && prev_gen == (self.blur_generation as u16)
        {
            self.inner.damage_since(scale, Some(prev_inner))
        } else {
            DamageSet::from_slice(&[Rectangle::from_size(self.geometry(scale).size)])
        }
    }

    fn opaque_regions(&self, _scale: Scale<f64>) -> OpaqueRegions<i32, Physical> {
        OpaqueRegions::default()
    }

    fn alpha(&self) -> f32 {
        self.inner.alpha()
    }

    fn kind(&self) -> Kind {
        self.inner.kind()
    }

    fn location(&self, scale: Scale<f64>) -> Point<i32, Physical> {
        self.inner.location(scale)
    }
}

impl RenderElement<GlesRenderer> for FrostedLayerRenderElement {
    fn draw(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        src: Rectangle<f64, BufferCoord>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
    ) -> Result<(), GlesError> {
        match self.inner.texture() {
            WaylandSurfaceTexture::Texture(tex) if self.inner.transform() == Transform::Normal => {
                let (uv_min, uv_size) = surface_uv_bounds(src, tex);
                let _ = frame.with_context(|gl| unsafe {
                    gl.ActiveTexture(ffi::TEXTURE1);
                    gl.BindTexture(ffi::TEXTURE_2D, self.blur_tex_id);
                    gl.ActiveTexture(ffi::TEXTURE0);
                });
                let res = frame.render_texture_from_to(
                    tex,
                    src,
                    dst,
                    damage,
                    opaque_regions,
                    self.inner.transform(),
                    self.inner.alpha(),
                    Some(&self.program),
                    &[
                        Uniform::new("u_blur_tex", 1i32),
                        Uniform::new("u_uv_min", uv_min),
                        Uniform::new("u_uv_size", uv_size),
                        Uniform::new("u_dst_origin", [dst.loc.x as f32, dst.loc.y as f32]),
                        Uniform::new(
                            "u_dst_size",
                            [dst.size.w.max(1) as f32, dst.size.h.max(1) as f32],
                        ),
                        Uniform::new(
                            "u_output_size",
                            [
                                self.output_physical_size.w.max(1) as f32,
                                self.output_physical_size.h.max(1) as f32,
                            ],
                        ),
                        Uniform::new("u_ignore_alpha", self.ignore_alpha),
                    ],
                );
                let _ = frame.with_context(|gl| unsafe {
                    gl.ActiveTexture(ffi::TEXTURE1);
                    gl.BindTexture(ffi::TEXTURE_2D, 0);
                    gl.ActiveTexture(ffi::TEXTURE0);
                });
                res
            }
            _ => self.inner.draw(frame, src, dst, damage, opaque_regions),
        }
    }

    fn underlying_storage(&self, _renderer: &mut GlesRenderer) -> Option<UnderlyingStorage<'_>> {
        None
    }
}

/// Wayland toplevel/subsurface render element combining antialiased SDF rounded corners,
/// opening animation scaling/fade, and real-time Dual-Kawase backdrop blur (`u_blur_tex`)
/// for translucent client regions.
#[derive(Debug)]
pub struct FrostedRoundedSurfaceRenderElement {
    pub inner: WaylandSurfaceRenderElement<GlesRenderer>,
    pub program: GlesTexProgram,
    pub blur_tex_id: u32,
    pub window_rect_output_local: Rectangle<i32, Logical>,
    pub render_scale: f64,
    pub corner_radius_logical: f32,
    pub open_scale: f32,
    pub open_alpha: f32,
    pub anim_generation: u16,
    pub output_physical_size: Size<i32, Physical>,
    pub ignore_alpha: f32,
    pub blur_generation: usize,
}

impl FrostedRoundedSurfaceRenderElement {
    fn scaled_window_rect_phys(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        let base = self
            .window_rect_output_local
            .to_physical_precise_round(scale);
        scale_rect_about_point(base, rect_center_f64(base), f64::from(self.open_scale))
    }

    fn scaled_elem_rect_phys(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        let base = self.inner.geometry(scale);
        let win = self
            .window_rect_output_local
            .to_physical_precise_round(scale);
        scale_rect_about_point(base, rect_center_f64(win), f64::from(self.open_scale))
    }

    fn combined_generation(&self) -> u16 {
        self.anim_generation
            .wrapping_mul(131)
            .wrapping_add(self.blur_generation as u16)
    }
}

impl Element for FrostedRoundedSurfaceRenderElement {
    fn id(&self) -> &Id {
        self.inner.id()
    }

    fn current_commit(&self) -> CommitCounter {
        pack_generation_commit(self.combined_generation(), self.inner.current_commit())
    }

    fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.scaled_elem_rect_phys(scale)
    }

    fn transform(&self) -> Transform {
        self.inner.transform()
    }

    fn src(&self) -> Rectangle<f64, BufferCoord> {
        self.inner.src()
    }

    fn damage_since(
        &self,
        scale: Scale<f64>,
        commit: Option<CommitCounter>,
    ) -> DamageSet<i32, Physical> {
        if let Some((prev_gen, prev_inner)) = commit.and_then(unpack_generation_commit)
            && prev_gen == self.combined_generation()
        {
            self.inner.damage_since(scale, Some(prev_inner))
        } else {
            DamageSet::from_slice(&[Rectangle::from_size(self.geometry(scale).size)])
        }
    }

    fn opaque_regions(&self, _scale: Scale<f64>) -> OpaqueRegions<i32, Physical> {
        OpaqueRegions::default()
    }

    fn alpha(&self) -> f32 {
        self.inner.alpha() * self.open_alpha
    }

    fn kind(&self) -> Kind {
        self.inner.kind()
    }

    fn location(&self, scale: Scale<f64>) -> Point<i32, Physical> {
        self.geometry(scale).loc
    }
}

impl RenderElement<GlesRenderer> for FrostedRoundedSurfaceRenderElement {
    fn draw(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        src: Rectangle<f64, BufferCoordsFallback>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
    ) -> Result<(), GlesError> {
        let effective_alpha = self.inner.alpha() * self.open_alpha;
        let scale = Scale::from(self.render_scale.max(0.5));
        let win_phys = self.scaled_window_rect_phys(scale);
        let radius_phys = self.corner_radius_logical * (self.render_scale as f32) * self.open_scale;

        match self.inner.texture() {
            WaylandSurfaceTexture::Texture(tex) if self.inner.transform() == Transform::Normal => {
                let (uv_min, uv_size) = surface_uv_bounds(src, tex);
                let surf_offset = [
                    (dst.loc.x - win_phys.loc.x) as f32,
                    (dst.loc.y - win_phys.loc.y) as f32,
                ];
                let surf_size = [dst.size.w.max(1) as f32, dst.size.h.max(1) as f32];
                let win_half = [
                    (win_phys.size.w as f32 * 0.5).max(1.0),
                    (win_phys.size.h as f32 * 0.5).max(1.0),
                ];

                let _ = frame.with_context(|gl| unsafe {
                    gl.ActiveTexture(ffi::TEXTURE1);
                    gl.BindTexture(ffi::TEXTURE_2D, self.blur_tex_id);
                    gl.ActiveTexture(ffi::TEXTURE0);
                });
                let res = frame.render_texture_from_to(
                    tex,
                    src,
                    dst,
                    damage,
                    opaque_regions,
                    self.inner.transform(),
                    effective_alpha,
                    Some(&self.program),
                    &[
                        Uniform::new("u_blur_tex", 1i32),
                        Uniform::new("u_uv_min", uv_min),
                        Uniform::new("u_uv_size", uv_size),
                        Uniform::new("u_surf_offset", surf_offset),
                        Uniform::new("u_surf_size", surf_size),
                        Uniform::new("u_win_half", win_half),
                        Uniform::new("u_radius", radius_phys),
                        Uniform::new("u_dst_origin", [dst.loc.x as f32, dst.loc.y as f32]),
                        Uniform::new(
                            "u_dst_size",
                            [dst.size.w.max(1) as f32, dst.size.h.max(1) as f32],
                        ),
                        Uniform::new(
                            "u_output_size",
                            [
                                self.output_physical_size.w.max(1) as f32,
                                self.output_physical_size.h.max(1) as f32,
                            ],
                        ),
                        Uniform::new("u_ignore_alpha", self.ignore_alpha),
                    ],
                );
                let _ = frame.with_context(|gl| unsafe {
                    gl.ActiveTexture(ffi::TEXTURE1);
                    gl.BindTexture(ffi::TEXTURE_2D, 0);
                    gl.ActiveTexture(ffi::TEXTURE0);
                });
                res
            }
            WaylandSurfaceTexture::Texture(tex) => frame.render_texture_from_to(
                tex,
                src,
                dst,
                damage,
                opaque_regions,
                self.inner.transform(),
                effective_alpha,
                None,
                &[],
            ),
            WaylandSurfaceTexture::SolidColor(color) => {
                if let Some((cdst, cdmg)) = clip_solid_rect_and_damage(dst, damage, win_phys) {
                    frame.draw_solid(cdst, &cdmg, *color * effective_alpha)
                } else {
                    Ok(())
                }
            }
        }
    }

    fn underlying_storage(&self, _renderer: &mut GlesRenderer) -> Option<UnderlyingStorage<'_>> {
        None
    }
}

type BufferCoordsFallback = BufferCoord;

fn surface_uv_bounds(src: Rectangle<f64, BufferCoord>, tex: &GlesTexture) -> ([f32; 2], [f32; 2]) {
    let tex_size = tex.size();
    let tw = tex_size.w.max(1) as f64;
    let th = tex_size.h.max(1) as f64;
    let sign_y = if tex.is_y_inverted() { -1.0 } else { 1.0 };
    let u_min = (src.loc.x / tw) as f32;
    let v_min = (sign_y * src.loc.y / th) as f32;
    let u_sz = ((src.size.w / tw) as f32).max(1e-5);
    let mut v_sz = (sign_y * src.size.h / th) as f32;
    if v_sz.abs() < 1e-5 {
        v_sz = if sign_y < 0.0 { -1e-5 } else { 1e-5 };
    }
    ([u_min, v_min], [u_sz, v_sz])
}

fn rect_center_f64(rect: Rectangle<i32, Physical>) -> Point<f64, Physical> {
    Point::from((
        f64::from(rect.loc.x) + f64::from(rect.size.w) * 0.5,
        f64::from(rect.loc.y) + f64::from(rect.size.h) * 0.5,
    ))
}

fn scale_rect_about_point(
    rect: Rectangle<i32, Physical>,
    center: Point<f64, Physical>,
    scale: f64,
) -> Rectangle<i32, Physical> {
    if (scale - 1.0).abs() < 1e-4 {
        return rect;
    }
    let left = center.x + (f64::from(rect.loc.x) - center.x) * scale;
    let top = center.y + (f64::from(rect.loc.y) - center.y) * scale;
    let right = center.x + (f64::from(rect.loc.x + rect.size.w) - center.x) * scale;
    let bottom = center.y + (f64::from(rect.loc.y + rect.size.h) - center.y) * scale;
    let x = left.round() as i32;
    let y = top.round() as i32;
    let w = (right.round() as i32 - x).max(1);
    let h = (bottom.round() as i32 - y).max(1);
    Rectangle::new((x, y).into(), (w, h).into())
}

fn rect_f64_to_phys(rect: Rectangle<f64, Logical>, scale: Scale<f64>) -> Rectangle<i32, Physical> {
    let scaled = rect.to_physical(scale);
    let x = scaled.loc.x.round() as i32;
    let y = scaled.loc.y.round() as i32;
    let right = (scaled.loc.x + scaled.size.w).round() as i32;
    let bottom = (scaled.loc.y + scaled.size.h).round() as i32;
    Rectangle::new(
        (x, y).into(),
        ((right - x).max(1), (bottom - y).max(1)).into(),
    )
}

#[allow(clippy::too_many_arguments)]
fn draw_clipped_texture(
    frame: &mut GlesFrame<'_, '_>,
    tex: &GlesTexture,
    src: Rectangle<f64, BufferCoordsFallback>,
    dst: Rectangle<i32, Physical>,
    damage: &[Rectangle<i32, Physical>],
    opaque_regions: &[Rectangle<i32, Physical>],
    transform: Transform,
    effective_alpha: f32,
    program: &GlesTexProgram,
    win_phys: Rectangle<i32, Physical>,
    radius_phys: f32,
) -> Result<(), GlesError> {
    if transform == Transform::Normal {
        let (uv_min, uv_size) = surface_uv_bounds(src, tex);
        let surf_offset = [
            (dst.loc.x - win_phys.loc.x) as f32,
            (dst.loc.y - win_phys.loc.y) as f32,
        ];
        let surf_size = [dst.size.w.max(1) as f32, dst.size.h.max(1) as f32];
        let win_half = [
            (win_phys.size.w as f32 * 0.5).max(1.0),
            (win_phys.size.h as f32 * 0.5).max(1.0),
        ];

        frame.render_texture_from_to(
            tex,
            src,
            dst,
            damage,
            opaque_regions,
            transform,
            effective_alpha,
            Some(program),
            &[
                Uniform::new("u_uv_min", uv_min),
                Uniform::new("u_uv_size", uv_size),
                Uniform::new("u_surf_offset", surf_offset),
                Uniform::new("u_surf_size", surf_size),
                Uniform::new("u_win_half", win_half),
                Uniform::new("u_radius", radius_phys),
            ],
        )
    } else {
        frame.render_texture_from_to(
            tex,
            src,
            dst,
            damage,
            opaque_regions,
            transform,
            effective_alpha,
            None,
            &[],
        )
    }
}

type ClippedSolidRect = (Rectangle<i32, Physical>, Vec<Rectangle<i32, Physical>>);

fn clip_solid_rect_and_damage(
    dst: Rectangle<i32, Physical>,
    damage: &[Rectangle<i32, Physical>],
    win_phys: Rectangle<i32, Physical>,
) -> Option<ClippedSolidRect> {
    let clipped = dst.intersection(win_phys)?;
    if clipped.size.w <= 0 || clipped.size.h <= 0 {
        return None;
    }
    let delta = dst.loc - clipped.loc;
    let bounds = Rectangle::from_size(clipped.size);
    let clipped_damage: Vec<Rectangle<i32, Physical>> = damage
        .iter()
        .filter_map(|d| {
            let shifted = Rectangle::new(d.loc + delta, d.size);
            shifted
                .intersection(bounds)
                .filter(|r| r.size.w > 0 && r.size.h > 0)
        })
        .collect();
    if clipped_damage.is_empty() {
        None
    } else {
        Some((clipped, clipped_damage))
    }
}

const GEN_SHIFT: u32 = usize::BITS - 16;
const INNER_COMMIT_MASK: usize = (1usize << GEN_SHIFT) - 1;

fn pack_generation_commit(generation: u16, inner: CommitCounter) -> CommitCounter {
    let inner_n = inner.distance(Some(CommitCounter::default())).unwrap_or(0) & INNER_COMMIT_MASK;
    CommitCounter::from(((generation as usize) << GEN_SHIFT) | inner_n)
}

fn unpack_generation_commit(commit: CommitCounter) -> Option<(u16, CommitCounter)> {
    let raw = commit.distance(Some(CommitCounter::default()))?;
    let gen_id = (raw >> GEN_SHIFT) as u16;
    let inner = CommitCounter::from(raw & INNER_COMMIT_MASK);
    Some((gen_id, inner))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_and_unpack_generation_commit_round_trips() {
        for generation in [0u16, 1, 42, u16::MAX] {
            for inner_raw in [0usize, 1, 17, 1024, INNER_COMMIT_MASK] {
                let packed = pack_generation_commit(generation, CommitCounter::from(inner_raw));
                let (decoded_gen, decoded_inner) =
                    unpack_generation_commit(packed).expect("packed commit should unpack");
                assert_eq!(decoded_gen, generation);
                assert_eq!(decoded_inner, CommitCounter::from(inner_raw));
            }
        }
    }

    #[test]
    fn generation_increment_never_collides_with_inner_increment() {
        let gen0_inner1 = pack_generation_commit(0, CommitCounter::from(1));
        let gen1_inner0 = pack_generation_commit(1, CommitCounter::from(0));
        let gen1_inner1 = pack_generation_commit(1, CommitCounter::from(1));

        assert_ne!(gen0_inner1, gen1_inner0);
        assert_ne!(gen1_inner0, gen1_inner1);

        let (g0, i0) = unpack_generation_commit(gen0_inner1).unwrap();
        let (g1, i1) = unpack_generation_commit(gen1_inner0).unwrap();
        assert_eq!((g0, i0), (0, CommitCounter::from(1)));
        assert_eq!((g1, i1), (1, CommitCounter::from(0)));
    }

    #[test]
    fn clip_solid_rect_and_damage_clamps_oversized_surface_to_window_bounds() {
        let win_phys = Rectangle::new((100, 80).into(), (400, 300).into());
        let oversized_dst = Rectangle::new((60, 40).into(), (480, 380).into());
        let damage = [Rectangle::from_size(oversized_dst.size)];

        let (cdst, cdmg) =
            clip_solid_rect_and_damage(oversized_dst, &damage, win_phys).expect("must overlap");
        assert_eq!(cdst, win_phys);
        assert_eq!(cdmg, vec![Rectangle::from_size(win_phys.size)]);

        let partial_damage = [Rectangle::new((10, 10).into(), (30, 30).into())];
        assert!(
            clip_solid_rect_and_damage(oversized_dst, &partial_damage, win_phys).is_none(),
            "damage strictly inside clipped CSD margin outside win_phys must be discarded"
        );
    }
}
