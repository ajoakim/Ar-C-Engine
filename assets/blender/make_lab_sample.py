"""Build the lab sample model and export it as GLB.

    blender --background --factory-startup --python assets/blender/make_lab_sample.py -- OUT.glb

A rounded cube (bevelled box, one level of subdivision, smooth shading, cube-projection UVs) with
one Principled BSDF material: a 64 x 64 checker albedo and a matching grooved normal map, both
packed into the file, roughness 0.35, metallic 0. The box is turned so three faces show (the
rotation is applied, so the file has identity node transforms). Output is deterministic for a given Blender version. See assets/README.md for the
export settings.
"""

import sys

import bpy

out = sys.argv[sys.argv.index("--") + 1] if "--" in sys.argv else "rounded_cube.glb"

bpy.ops.wm.read_factory_settings(use_empty=True)

bpy.ops.mesh.primitive_cube_add(size=2.0)
obj = bpy.context.active_object
obj.name = "rounded_cube"

bev = obj.modifiers.new("bevel", "BEVEL")
bev.width = 0.3
bev.segments = 3
bev.limit_method = "NONE"
sub = obj.modifiers.new("subsurf", "SUBSURF")
sub.levels = 1
sub.render_levels = 1
bpy.ops.object.modifier_apply(modifier=bev.name)
bpy.ops.object.modifier_apply(modifier=sub.name)
bpy.ops.object.shade_smooth()
obj.rotation_euler = (0.45, 0.0, 0.6)
bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)

# UVs: cube projection gives each face of the box its own island and no stretching.
bpy.ops.object.mode_set(mode="EDIT")
bpy.ops.mesh.select_all(action="SELECT")
bpy.ops.uv.cube_project(cube_size=2.0)
bpy.ops.object.mode_set(mode="OBJECT")

# Checker albedo, packed so the GLB is self-contained.
size = 64
img = bpy.data.images.new("checker", size, size)
px = []
for y in range(size):
    for x in range(size):
        light = ((x // 8) + (y // 8)) % 2 == 0
        px += [0.9, 0.85, 0.7, 1.0] if light else [0.55, 0.12, 0.08, 1.0]
img.pixels = px
img.pack()

# Normal map (linear, +Y up): a groove along the edge of every checker square.
nimg = bpy.data.images.new("grooves", size, size, is_data=True)
npx = []
for y in range(size):
    for x in range(size):
        nx = {0: 0.35, 7: -0.35}.get(x % 8, 0.0)
        ny = {0: 0.35, 7: -0.35}.get(y % 8, 0.0)
        npx += [0.5 + 0.5 * nx, 0.5 + 0.5 * ny, 0.5 + 0.5 * (1.0 - nx * nx - ny * ny) ** 0.5, 1.0]
nimg.pixels = npx
nimg.colorspace_settings.name = "Non-Color"
nimg.pack()

mat = bpy.data.materials.new("sample")
if not mat.node_tree:  # older Blender needs this; 5.x creates the tree
    mat.use_nodes = True
bsdf = mat.node_tree.nodes["Principled BSDF"]
tex = mat.node_tree.nodes.new("ShaderNodeTexImage")
tex.image = img
mat.node_tree.links.new(tex.outputs["Color"], bsdf.inputs["Base Color"])
ntex = mat.node_tree.nodes.new("ShaderNodeTexImage")
ntex.image = nimg
nmap = mat.node_tree.nodes.new("ShaderNodeNormalMap")
mat.node_tree.links.new(ntex.outputs["Color"], nmap.inputs["Color"])
mat.node_tree.links.new(nmap.outputs["Normal"], bsdf.inputs["Normal"])
bsdf.inputs["Roughness"].default_value = 0.35
bsdf.inputs["Metallic"].default_value = 0.0
obj.data.materials.append(mat)

bpy.ops.export_scene.gltf(
    filepath=out,
    export_format="GLB",
    export_yup=True,
    export_apply=True,
    export_texcoords=True,
    export_normals=True,
    export_tangents=True,
    export_materials="EXPORT",
    export_image_format="AUTO",
    export_cameras=False,
    export_lights=False,
)
print("wrote", out)
