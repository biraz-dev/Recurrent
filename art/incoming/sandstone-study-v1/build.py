"""Run with Blender --background --python build.py; outputs beside this file."""
import bpy, math, random
from pathlib import Path
from mathutils import Vector

OUT = Path(__file__).resolve().parent
bpy.ops.object.select_all(action='SELECT')
bpy.ops.object.delete(use_global=False)
rng = random.Random(41)
image = bpy.data.images.new('Sandstone grain', width=128, height=128)
pixels = []
for y in range(128):
    for x in range(128):
        grain = rng.uniform(-0.045, 0.045) + 0.025 * math.sin(x*.22 + y*.11)
        pixels.extend([.61+grain, .44+grain, .27+grain, 1])
image.pixels = pixels
image.filepath_raw = str(OUT/'sandstone-grain.png')
image.file_format = 'PNG'
image.save()
image.pack()
mat = bpy.data.materials.new('Warm weathered sandstone')
mat.use_nodes = True
bsdf = mat.node_tree.nodes.get('Principled BSDF')
bsdf.inputs['Roughness'].default_value = .9
tex = mat.node_tree.nodes.new('ShaderNodeTexImage')
tex.image = image
tex.interpolation = 'Closest'
mat.node_tree.links.new(tex.outputs['Color'], bsdf.inputs['Base Color'])

def block(name, location, scale, bevel=.025):
    bpy.ops.mesh.primitive_cube_add(size=1, location=location)
    ob = bpy.context.object
    ob.name = name
    ob.dimensions = scale
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    ob.data.materials.append(mat)
    mod = ob.modifiers.new('Worn edges', 'BEVEL')
    mod.width = bevel
    mod.segments = 2
    bpy.ops.object.modifier_apply(modifier=mod.name)
    return ob

def finish(name, objects):
    bpy.ops.object.select_all(action='DESELECT')
    for ob in objects: ob.select_set(True)
    bpy.context.view_layer.objects.active = objects[0]
    bpy.ops.object.join()
    ob = bpy.context.object
    ob.name = name
    bpy.context.scene.cursor.location = (0,0,0)
    bpy.ops.object.origin_set(type='ORIGIN_CURSOR')
    bpy.ops.object.mode_set(mode='EDIT')
    bpy.ops.mesh.select_all(action='SELECT')
    bpy.ops.uv.smart_project(island_margin=.025)
    bpy.ops.object.mode_set(mode='OBJECT')
    bpy.ops.export_scene.gltf(filepath=str(OUT/(name+'.glb')), export_format='GLB', use_selection=True)
    return ob

modules=[]
pieces=[]
for row in range(6):
    for col in range(4):
        pieces.append(block('Wall block',(-.75+col*.5,0,.25+row*.5),(.485,.38,.485)))
for z in [.08,2.92]: pieces.append(block('Wall trim',(0,-.03,z),(2,.48,.14)))
modules.append(finish('wall-2m',pieces))

pieces=[]
for x in [-1.0,1.0]:
    for row in range(4): pieces.append(block('Arch pier',(x,0,.225+row*.45),(.44,.5,.435)))
for i in range(11):
    a0=i*math.pi/11+.008; a1=(i+1)*math.pi/11-.008
    verts=[]
    for y in [-.25,.25]:
        for radius,a in [(1.23,a0),(1.23,a1),(.77,a1),(.77,a0)]:
            verts.append((radius*math.cos(a),y,1.8+radius*math.sin(a)))
    mesh=bpy.data.meshes.new('Voussoir')
    mesh.from_pydata(verts,[],[(0,3,2,1),(4,5,6,7),(0,1,5,4),(1,2,6,5),(2,3,7,6),(3,0,4,7)])
    mesh.update()
    ob=bpy.data.objects.new('Arch stone',mesh)
    bpy.context.collection.objects.link(ob)
    ob.data.materials.append(mat)
    pieces.append(ob)
pieces.append(block('Worn sill',(0,0,.035),(2.45,.65,.07),.015))
modules.append(finish('archway-2p5m',pieces))

pieces=[]
for x in range(4):
    for y in range(4): pieces.append(block('Floor flag',(-.75+x*.5,-.75+y*.5,.06),(.485,.485,.12),.012))
modules.append(finish('floor-2m',pieces))

pieces=[block('Column base',(0,0,.13),(.78,.78,.26)),block('Column crown',(0,0,2.43),(.76,.76,.24))]
for i in range(5): pieces.append(block('Column drum',(0,0,.46+i*.4),(.52,.52,.385)))
modules.append(finish('pillar-2p5m',pieces))

for ob,loc in zip(modules,[(-2.5,1,0),(0,1,0),(0,-1,0),(2.2,1,0)]): ob.location=loc
bpy.ops.object.select_all(action='DESELECT')
for ob in modules: ob.select_set(True)
bpy.ops.export_scene.gltf(filepath=str(OUT/'study-layout.glb'),export_format='GLB',use_selection=True)
scene=bpy.context.scene
scene.render.engine='CYCLES'
scene.cycles.samples=24
scene.cycles.use_denoising=False
bpy.context.preferences.filepaths.save_version=0
scene.render.resolution_x=1000
scene.render.resolution_y=750
scene.render.resolution_percentage=100
scene.world.color=(.22,.22,.22)
bpy.ops.object.light_add(type='AREA',location=(-3,-4,7))
bpy.context.object.data.energy=1700
bpy.context.object.data.shape='DISK'
bpy.context.object.data.size=5
bpy.ops.object.camera_add(location=(7,-10,6))
camera=bpy.context.object
camera.rotation_euler=(Vector((0,.2,1.2))-camera.location).to_track_quat('-Z','Y').to_euler()
camera.data.type='ORTHO'
camera.data.ortho_scale=8.7
scene.camera=camera
scene.render.film_transparent=True
scene.render.filepath=str(OUT/'preview.png')
bpy.ops.wm.save_as_mainfile(filepath=str(OUT/'sandstone-study.blend'))
bpy.ops.render.render(write_still=True)
