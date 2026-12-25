use wgpu::util::DeviceExt;

pub struct Mesh {
    pub vertex_buffer: wgpu::Buffer,
    pub index_buffer: wgpu::Buffer,
    pub index_count: u32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub tex_coords: [f32; 2],
    pub material: f32,
    pub joint: f32,
    /// Baked ambient occlusion: 1 in the open, 0 fully enclosed.
    pub ao: f32,
}

impl Mesh {
    pub fn from_gltf(device: &wgpu::Device, bytes: &[u8]) -> anyhow::Result<Self> {
        let (doc, buffers, _) = gltf::import_slice(bytes)?;

        let mut vertices = Vec::new();
        let mut indices = Vec::new();

        for mesh in doc.meshes() {
            for primitive in mesh.primitives() {
                let reader = primitive.reader(|buffer| Some(&buffers[buffer.index()]));

                let positions: Vec<_> = reader
                    .read_positions()
                    .ok_or(anyhow::anyhow!("No positions"))?
                    .collect();
                let normals: Vec<_> = reader
                    .read_normals()
                    .ok_or(anyhow::anyhow!("No normals"))?
                    .collect();
                let tex_coords: Vec<_> = if let Some(iter) = reader.read_tex_coords(0) {
                    iter.into_f32().collect()
                } else {
                    vec![[0.0, 0.0]; positions.len()]
                };

                for i in 0..positions.len() {
                    vertices.push(Vertex {
                        position: positions[i],
                        normal: normals[i],
                        tex_coords: tex_coords[i],
                        material: 0.0,
                        joint: 0.0,
                        ao: 1.0,
                    });
                }

                if let Some(iter) = reader.read_indices() {
                    for index in iter.into_u32() {
                        indices.push(index);
                    }
                }
            }
        }

        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Vertex Buffer"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Index Buffer"),
            contents: bytemuck::cast_slice(&indices),
            usage: wgpu::BufferUsages::INDEX,
        });

        Ok(Self {
            vertex_buffer,
            index_buffer,
            index_count: indices.len() as u32,
        })
    }

    pub fn create_pyramid(device: &wgpu::Device) -> Self {
        let apex = [0.0, 0.0, 0.2]; // apex pointing up
        let base0 = [-0.05, -0.05, 0.0];
        let base1 = [0.05, -0.05, 0.0];
        let base2 = [0.05, 0.05, 0.0];
        let base3 = [-0.05, 0.05, 0.0];

        let vertices = vec![
            // Base face (2 triangles)
            Vertex {
                position: base0,
                normal: [0.0, 0.0, -1.0],
                tex_coords: [0.0, 0.0],
                material: 0.0,
                joint: 0.0,
                ao: 1.0,
            },
            Vertex {
                position: base1,
                normal: [0.0, 0.0, -1.0],
                tex_coords: [1.0, 0.0],
                material: 0.0,
                joint: 0.0,
                ao: 1.0,
            },
            Vertex {
                position: base2,
                normal: [0.0, 0.0, -1.0],
                tex_coords: [1.0, 1.0],
                material: 0.0,
                joint: 0.0,
                ao: 1.0,
            },
            Vertex {
                position: base3,
                normal: [0.0, 0.0, -1.0],
                tex_coords: [0.0, 1.0],
                material: 0.0,
                joint: 0.0,
                ao: 1.0,
            },
            // Side faces
            Vertex {
                position: base0,
                normal: [-0.7, 0.0, 0.7],
                tex_coords: [0.0, 0.0],
                material: 0.0,
                joint: 0.0,
                ao: 1.0,
            },
            Vertex {
                position: base1,
                normal: [0.0, -0.7, 0.7],
                tex_coords: [1.0, 0.0],
                material: 0.0,
                joint: 0.0,
                ao: 1.0,
            },
            Vertex {
                position: apex,
                normal: [0.0, 0.0, 1.0],
                tex_coords: [0.5, 1.0],
                material: 0.0,
                joint: 0.0,
                ao: 1.0,
            },
            Vertex {
                position: base1,
                normal: [0.7, 0.0, 0.7],
                tex_coords: [0.0, 0.0],
                material: 0.0,
                joint: 0.0,
                ao: 1.0,
            },
            Vertex {
                position: base2,
                normal: [0.0, 0.7, 0.7],
                tex_coords: [1.0, 0.0],
                material: 0.0,
                joint: 0.0,
                ao: 1.0,
            },
            Vertex {
                position: apex,
                normal: [0.0, 0.0, 1.0],
                tex_coords: [0.5, 1.0],
                material: 0.0,
                joint: 0.0,
                ao: 1.0,
            },
            Vertex {
                position: base2,
                normal: [0.0, 0.7, 0.7],
                tex_coords: [0.0, 0.0],
                material: 0.0,
                joint: 0.0,
                ao: 1.0,
            },
            Vertex {
                position: base3,
                normal: [-0.7, 0.0, 0.7],
                tex_coords: [1.0, 0.0],
                material: 0.0,
                joint: 0.0,
                ao: 1.0,
            },
            Vertex {
                position: apex,
                normal: [0.0, 0.0, 1.0],
                tex_coords: [0.5, 1.0],
                material: 0.0,
                joint: 0.0,
                ao: 1.0,
            },
            Vertex {
                position: base3,
                normal: [0.0, -0.7, 0.7],
                tex_coords: [0.0, 0.0],
                material: 0.0,
                joint: 0.0,
                ao: 1.0,
            },
            Vertex {
                position: base0,
                normal: [0.7, 0.0, 0.7],
                tex_coords: [1.0, 0.0],
                material: 0.0,
                joint: 0.0,
                ao: 1.0,
            },
            Vertex {
                position: apex,
                normal: [0.0, 0.0, 1.0],
                tex_coords: [0.5, 1.0],
                material: 0.0,
                joint: 0.0,
                ao: 1.0,
            },
        ];

        let indices: Vec<u32> = vec![
            0, 2, 1, 0, 3, 2, // base
            4, 5, 6, // front side
            7, 8, 9, // right side
            10, 11, 12, // back side
            13, 14, 15, // left side
        ];

        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Pyramid Vertex Buffer"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Pyramid Index Buffer"),
            contents: bytemuck::cast_slice(&indices),
            usage: wgpu::BufferUsages::INDEX,
        });

        Self {
            vertex_buffer,
            index_buffer,
            index_count: indices.len() as u32,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mesh_from_gltf_loader() {
        // Minimal valid GLTF 2.0 JSON payload with a single mesh primitive
        let gltf_json = r#"{
            "asset": {"version": "2.0"},
            "scenes": [{"nodes": [0]}],
            "nodes": [{"mesh": 0}],
            "meshes": [{
                "primitives": [{
                    "attributes": {
                        "POSITION": 0,
                        "NORMAL": 1
                    },
                    "indices": 2
                }]
            }],
            "buffers": [{
                "byteLength": 92,
                "uri": "data:application/octet-stream;base64,AAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAgD8AAAAAAAAAAAAAAAAAAIA/AAAAAAAAAAAAAIA/AAAAAAAAAAAAAIA/AAAAAAAAAAABAAIAAAAAAAEA"
            }],
            "bufferViews": [
                {"buffer": 0, "byteOffset": 0, "byteLength": 36},
                {"buffer": 0, "byteOffset": 36, "byteLength": 36},
                {"buffer": 0, "byteOffset": 72, "byteLength": 12}
            ],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [-1.0, -1.0, 0.0], "max": [1.0, 1.0, 0.0]},
                {"bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC3"},
                {"bufferView": 2, "componentType": 5123, "count": 3, "type": "SCALAR"}
            ]
        }"#;

        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let adapter =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()));
        if let Some(adapter) = adapter
            && let Ok((device, _)) =
                pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default(), None))
        {
            let res = Mesh::from_gltf(&device, gltf_json.as_bytes());
            match res {
                Ok(mesh) => assert_eq!(mesh.index_count, 3),
                Err(e) => panic!("GLTF loader failed to parse valid GLTF payload: {:?}", e),
            }
        }
    }
}
