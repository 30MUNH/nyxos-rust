use super::mesh::{Instance, Mesh, vertices};
use eframe::glow::{self, HasContext};
use glam::{Mat4, Vec3};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Copy, PartialEq)]
pub struct Frame {
    pub camera: Mat4,
    pub revision: u64,
    pub day: f32,
    pub angle: f32,
    pub time: f32,
}

struct Group {
    batch: Batch,
    shape: usize,
    count: i32,
    center: Vec3,
    extent: Vec3,
}
impl Group {
    fn new(gl: &glow::Context, shape: usize, parts: &[Instance]) -> Result<Self, String> {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        for part in parts {
            let m = Mat4::from_cols_array(&part.matrix);
            let p = m.w_axis.truncate();
            let half = (m.x_axis.abs() + m.y_axis.abs() + m.z_axis.abs()).truncate();
            lo = lo.min(p - half);
            hi = hi.max(p + half);
        }
        let batch = unsafe {
            let batch = Batch::new(gl, shape)?;
            batch.upload(gl, parts);
            batch
        };
        Ok(Self {
            batch,
            shape,
            count: parts.len() as i32,
            center: (hi + lo) * 0.5,
            extent: (hi - lo) * 0.5,
        })
    }
    fn visible(&self, view: Mat4) -> bool {
        let mut extent = self.extent;
        if self.shape == 4 {
            extent.x = 240.;
        } // cars wrap along the road
        let w = view.row(3);
        for i in 0..3 {
            let axis = view.row(i);
            for plane in [w + axis, w - axis] {
                if plane.dot(self.center.extend(1.)) + plane.truncate().abs().dot(extent) < 0. {
                    return false;
                }
            }
        }
        true
    }
}

const VERT: &str = r#"
layout(location=0) in vec3 position;
layout(location=1) in vec3 normal;
layout(location=2) in mat4 model;
layout(location=6) in vec4 color;
layout(location=7) in vec4 daylight;
uniform mat4 camera;
uniform vec3 sun;
uniform float day;
uniform float time;
uniform bool cars;
out vec3 tint;
out vec3 location;
out float emissive;
void main(){
   vec4 world=model * vec4(position,1.);
   if(cars){
       float shift=time*(model[3].z>33.5?6.2:-7.0);
       world.x+=mod(model[3].x+shift+80.,220.)-80.-model[3].x;
   }
   location=world.xyz;
   vec3 n=normalize(transpose(inverse(mat3(model)))*normal);
   float diffuse=max(dot(sun,n),0.);
   bool room=all(greaterThanEqual(location.xz,vec2(-0.25))) && all(lessThanEqual(location.xz,vec2(60.25,24.25)));
   vec3 night=room ? vec3(0.86,0.85,0.86) : vec3(0.22,0.27,0.43);
   vec3 fill=mix(night,room ? vec3(0.89,0.90,0.92) : vec3(0.62,0.69,0.78),day);
   vec3 light=fill*(0.66+0.34*n.y)+vec3(1.,0.94,0.83)*diffuse*(0.12+0.10*day);
   emissive=color.a;
   tint=mix(color.rgb,daylight.rgb,day)*mix(light,vec3(1.),emissive);
   gl_Position=camera*world;
}
"#;
const FRAG: &str = include_str!("lighting.glsl");
struct Batch {
    vao: glow::VertexArray,
    geometry: glow::Buffer,
    instances: glow::Buffer,
    count: i32,
}
impl Batch {
    unsafe fn new(gl: &glow::Context, shape: usize) -> Result<Self, String> {
        unsafe {
            let vao = gl.create_vertex_array()?;
            let geometry = gl.create_buffer()?;
            let instances = gl.create_buffer()?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(geometry));
            let data = vertices(shape);
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                bytemuck::cast_slice(&data),
                glow::STATIC_DRAW,
            );
            for i in 0..2 {
                gl.enable_vertex_attrib_array(i);
                gl.vertex_attrib_pointer_f32(i, 3, glow::FLOAT, false, 24, (i * 12) as i32);
            }
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(instances));
            for i in 0..6 {
                gl.enable_vertex_attrib_array(2 + i);
                gl.vertex_attrib_pointer_f32(2 + i, 4, glow::FLOAT, false, 96, (i * 16) as i32);
                gl.vertex_attrib_divisor(2 + i, 1);
            }
            gl.bind_vertex_array(None);
            Ok(Self {
                vao,
                geometry,
                instances,
                count: data.len() as i32,
            })
        }
    }
    unsafe fn upload(&self, gl: &glow::Context, data: &[Instance]) {
        unsafe {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.instances));
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                bytemuck::cast_slice(data),
                glow::STATIC_DRAW,
            );
        }
    }
    unsafe fn draw(&self, gl: &glow::Context, data: &[Instance], changed: bool) {
        if data.is_empty() {
            return;
        }
        unsafe {
            gl.bind_vertex_array(Some(self.vao));
            if changed {
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.instances));
                gl.buffer_data_u8_slice(
                    glow::ARRAY_BUFFER,
                    bytemuck::cast_slice(data),
                    glow::STREAM_DRAW,
                );
            }
            gl.draw_arrays_instanced(glow::TRIANGLES, 0, self.count, data.len() as i32);
        }
    }
}
pub struct Renderer {
    program: glow::Program,
    city: Vec<Group>,
    uploaded: AtomicU64,
    #[cfg(not(target_arch = "wasm32"))]
    cache: std::sync::Mutex<super::frame_cache::Cache>,
    shadows: glow::Texture,
    boxes: Batch,
    round: Batch,
    fine: Batch,
}
impl Renderer {
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        // The same instanced meshes run on native GL and WebGL 2.
        unsafe {
            let version = if gl.version().is_embedded {
                "#version 300 es\nprecision highp float;\n"
            } else {
                "#version 330 core\n"
            };
            let program = gl.create_program()?;
            for (ty, src) in [(glow::VERTEX_SHADER, VERT), (glow::FRAGMENT_SHADER, FRAG)] {
                let shader = gl.create_shader(ty)?;
                gl.shader_source(shader, &format!("{version}{src}"));
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    return Err(gl.get_shader_info_log(shader));
                }
                gl.attach_shader(program, shader);
                gl.delete_shader(shader);
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(gl.get_program_info_log(program));
            }
            let mut city = vec![];
            let groups = super::world::batches();
            let shadows = super::shadows::bake(gl, &groups)?;
            for (shape, parts) in groups.into_iter().enumerate() {
                if shape > 3 {
                    city.push(Group::new(gl, shape, &parts)?);
                    continue;
                }
                // Partition once. Buildings, landscaping and remote rooms can
                // be skipped with a handful of bounds checks when zoomed in.
                let mut zones: [Vec<Instance>; 8] = Default::default();
                for part in parts {
                    let x = part.matrix[12];
                    let z = part.matrix[14];
                    let zone = if part.matrix[0].abs() > 20. || part.matrix[10].abs() > 20. {
                        0
                    } else if z < 0. {
                        1
                    } else if z > 24. {
                        2
                    } else if x < 0. {
                        3
                    } else if x > 60. {
                        4
                    } else {
                        5 + (x / 20.).min(2.) as usize
                    };
                    zones[zone].push(part);
                }
                for zone in zones.iter().filter(|z| !z.is_empty()) {
                    city.push(Group::new(gl, shape, zone)?);
                }
            }
            Ok(Self {
                program,
                uploaded: AtomicU64::new(0),
                #[cfg(not(target_arch = "wasm32"))]
                cache: Default::default(),
                shadows,
                city,
                boxes: Batch::new(gl, 0)?,
                round: Batch::new(gl, 1)?,
                fine: Batch::new(gl, 6)?,
            })
        }
    }
    pub fn paint(
        &self,
        info: eframe::egui::PaintCallbackInfo,
        painter: &eframe::egui_glow::Painter,
        mesh: &Mesh,
        frame: Frame,
        moving: bool,
    ) {
        let draw = || self.render(painter.gl(), mesh, frame);
        #[cfg(not(target_arch = "wasm32"))]
        self.cache
            .lock()
            .unwrap()
            .paint(info, painter, frame, moving, draw);
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (info, moving);
            draw();
        }
    }
    fn render(&self, gl: &glow::Context, mesh: &Mesh, frame: Frame) {
        let Frame {
            camera,
            revision,
            day,
            angle,
            time,
        } = frame;
        let changed = self.uploaded.swap(revision, Ordering::Relaxed) != revision;
        unsafe {
            gl.enable(glow::DEPTH_TEST);
            gl.depth_mask(true);
            gl.depth_func(glow::LESS);
            gl.clear_depth_f32(1.);
            gl.clear(glow::DEPTH_BUFFER_BIT);
            gl.disable(glow::CULL_FACE);
            gl.disable(glow::BLEND);
            gl.use_program(Some(self.program));
            let uniform = |name| gl.get_uniform_location(self.program, name);
            gl.uniform_matrix_4_f32_slice(
                uniform("camera").as_ref(),
                false,
                &camera.to_cols_array(),
            );
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.shadows));
            gl.uniform_1_i32(uniform("shadows").as_ref(), 0);
            gl.uniform_1_f32(uniform("day").as_ref(), day);
            gl.uniform_3_f32(
                uniform("sun").as_ref(),
                0.61 * angle.cos(),
                0.79,
                0.61 * angle.sin(),
            );
            gl.uniform_1_f32(uniform("time").as_ref(), time);
            gl.uniform_1_f32(uniform("opacity").as_ref(), 1.);
            gl.uniform_1_i32(uniform("cars").as_ref(), 0);
            let mut cars = false;
            for group in &self.city {
                let i = group.shape;
                let batch = &group.batch;
                if i != 5 && !group.visible(camera) {
                    continue;
                }
                if cars != (i == 4) {
                    cars = i == 4;
                    gl.uniform_1_i32(uniform("cars").as_ref(), i32::from(cars));
                }
                if i == 5 {
                    self.boxes.draw(gl, &mesh.boxes, changed);
                    self.round.draw(gl, &mesh.round, changed);
                    self.fine.draw(gl, &mesh.fine, changed);
                    gl.enable(glow::BLEND);
                    gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
                    gl.uniform_1_f32(uniform("opacity").as_ref(), 0.24);
                }
                gl.bind_vertex_array(Some(batch.vao));
                gl.draw_arrays_instanced(glow::TRIANGLES, 0, batch.count, group.count);
            }
            gl.blend_func_separate(
                glow::ONE,
                glow::ONE_MINUS_SRC_ALPHA,
                glow::ONE_MINUS_DST_ALPHA,
                glow::ONE,
            );
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.use_program(None);
            gl.disable(glow::DEPTH_TEST);
            gl.enable(glow::BLEND);
        }
    }
    pub fn destroy(&self, gl: &glow::Context) {
        unsafe {
            for batch in
                self.city
                    .iter()
                    .map(|g| &g.batch)
                    .chain([&self.boxes, &self.round, &self.fine])
            {
                gl.delete_vertex_array(batch.vao);
                gl.delete_buffer(batch.geometry);
                gl.delete_buffer(batch.instances);
            }
            #[cfg(not(target_arch = "wasm32"))]
            self.cache.lock().unwrap().destroy(gl);
            gl.delete_texture(self.shadows);
            gl.delete_program(self.program);
        }
    }
}
