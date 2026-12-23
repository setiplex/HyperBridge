import bpy
import math
import subprocess
from pathlib import Path
from bpy.props import BoolProperty, IntProperty, StringProperty
from mathutils import Vector

SOURCE_COLLECTION = "HyperBridge - Trellis GLB"


def source_meshes():
    collection = bpy.data.collections.get(SOURCE_COLLECTION)
    return [obj for obj in collection.objects if obj.type == "MESH"] if collection else []


def select_only(objects, active=None):
    bpy.ops.object.select_all(action="DESELECT")
    for obj in objects:
        obj.select_set(True)
    if active:
        bpy.context.view_layer.objects.active = active


def add_motion_pack(rig):
    """Create simple, reusable actions on Rigify FK controls."""
    rig.animation_data_create()
    controls = {
        "root": ("root",),
        "torso": ("torso", "chest"),
        "arm_l": ("upper_arm_fk.L", "upper_arm_ik.L"),
        "arm_r": ("upper_arm_fk.R", "upper_arm_ik.R"),
        "forearm_r": ("forearm_fk.R", "forearm_ik.R"),
        "leg_l": ("thigh_fk.L", "thigh_ik.L"),
        "leg_r": ("thigh_fk.R", "thigh_ik.R"),
        "shin_l": ("shin_fk.L",),
        "shin_r": ("shin_fk.R",),
    }

    def bone(key):
        return next((rig.pose.bones.get(name) for name in controls[key] if rig.pose.bones.get(name)), None)

    if not bone("root") or not bone("arm_l") or not bone("leg_l"):
        raise RuntimeError("The generated Rigify controls required for the motion pack were not found")

    clips = {
        "Idle": (48, [
            (1, {"torso": (0, 0, 0)}), (24, {"torso": (2, 0, 0)}), (48, {"torso": (0, 0, 0)}),
        ]),
        "Walk": (32, [
            (1, {"leg_l": (28, 0, 0), "leg_r": (-28, 0, 0), "arm_l": (-22, 0, 0), "arm_r": (22, 0, 0)}),
            (16, {"leg_l": (-28, 0, 0), "leg_r": (28, 0, 0), "arm_l": (22, 0, 0), "arm_r": (-22, 0, 0)}),
            (32, {"leg_l": (28, 0, 0), "leg_r": (-28, 0, 0), "arm_l": (-22, 0, 0), "arm_r": (22, 0, 0)}),
        ]),
        "Run": (20, [
            (1, {"leg_l": (48, 0, 0), "leg_r": (-40, 0, 0), "arm_l": (-38, 0, 0), "arm_r": (38, 0, 0), "torso": (10, 0, 0)}),
            (10, {"leg_l": (-40, 0, 0), "leg_r": (48, 0, 0), "arm_l": (38, 0, 0), "arm_r": (-38, 0, 0), "torso": (10, 0, 0)}),
            (20, {"leg_l": (48, 0, 0), "leg_r": (-40, 0, 0), "arm_l": (-38, 0, 0), "arm_r": (38, 0, 0), "torso": (10, 0, 0)}),
        ]),
        "Wave": (60, [
            (1, {"arm_r": (0, 0, -80), "forearm_r": (0, 0, -75)}),
            (15, {"arm_r": (0, 0, -80), "forearm_r": (0, 25, -75)}),
            (30, {"arm_r": (0, 0, -80), "forearm_r": (0, -25, -75)}),
            (45, {"arm_r": (0, 0, -80), "forearm_r": (0, 25, -75)}),
            (60, {"arm_r": (0, 0, -80), "forearm_r": (0, 0, -75)}),
        ]),
        "Dance": (48, [
            (1, {"torso": (0, 0, -12), "arm_l": (0, 0, 55), "arm_r": (0, 0, -25)}),
            (12, {"torso": (0, 0, 12), "arm_l": (0, 0, 25), "arm_r": (0, 0, -55)}),
            (24, {"torso": (0, 0, -12), "arm_l": (0, 0, 55), "arm_r": (0, 0, -25)}),
            (36, {"torso": (0, 0, 12), "arm_l": (0, 0, 25), "arm_r": (0, 0, -55)}),
            (48, {"torso": (0, 0, -12), "arm_l": (0, 0, 55), "arm_r": (0, 0, -25)}),
        ]),
    }

    for name in clips:
        old = bpy.data.actions.get(name)
        if old:
            bpy.data.actions.remove(old)
    created = []
    for name, (end_frame, poses) in clips.items():
        action = bpy.data.actions.new(name=name)
        rig.animation_data.action = action
        for frame, rotations in poses:
            for key, degrees in rotations.items():
                pose_bone = bone(key)
                if not pose_bone:
                    continue
                pose_bone.rotation_mode = "XYZ"
                pose_bone.rotation_euler = tuple(math.radians(value) for value in degrees)
                pose_bone.keyframe_insert(data_path="rotation_euler", frame=frame, group=pose_bone.name)
        action.frame_start = 1
        action.frame_end = end_frame
        created.append(action)
    rig.animation_data.action = created[0]
    return created


class HB_OT_add_motion_pack(bpy.types.Operator):
    bl_idname = "hyperbridge.add_motion_pack"
    bl_label = "Add Motion Pack"
    bl_description = "Add Idle, Walk, Run, Wave, and Dance animation clips"

    def execute(self, context):
        rig = bpy.data.objects.get("HB_Rigify_Rig")
        if not rig:
            self.report({"ERROR"}, "Generate the Rigify rig first")
            return {"CANCELLED"}
        try:
            actions = add_motion_pack(rig)
        except Exception as error:
            self.report({"ERROR"}, f"Motion pack could not be created: {error}")
            return {"CANCELLED"}
        self.report({"INFO"}, "Added motion clips: " + ", ".join(action.name for action in actions))
        return {"FINISHED"}


class HB_OT_auto_rig_trellis_glb(bpy.types.Operator):
    bl_idname = "hyperbridge.auto_rig_trellis_glb"
    bl_label = "AI Auto Rig Trellis GLB"
    bl_description = "Use TokenRig AI to predict a geometry-aware skeleton and skin weights"

    filepath: StringProperty(subtype="FILE_PATH")
    filter_glob: StringProperty(default="*.glb", options={"HIDDEN"})

    _process = None
    _timer = None
    _log_handle = None
    _log_path = None
    _output = None

    def invoke(self, context, event):
        context.window_manager.fileselect_add(self)
        return {"RUNNING_MODAL"}

    def execute(self, context):
        if not self.filepath.lower().endswith(".glb") or not Path(self.filepath).is_file():
            self.report({"ERROR"}, "Choose an existing Trellis .glb file")
            return {"CANCELLED"}

        runner = Path.home() / "AppData" / "Local" / "HyperBridge" / "OmniRig" / "Rigify" / "Run-TokenRig-Windows.ps1"
        output = Path.home() / "Downloads" / f"{Path(self.filepath).stem} AI Rigged.glb"
        if not runner.is_file():
            self.report({"ERROR"}, "TokenRig is not installed; run the Rigify OmniRig installer")
            return {"CANCELLED"}
        command = ["powershell.exe", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass",
                   "-File", str(runner), "-InputPath", self.filepath, "-OutputPath", str(output)]
        self._output = output
        self._log_path = Path.home() / "AppData" / "Local" / "HyperBridge" / "OmniRig" / "Rigify" / "tokenrig-last-run.log"
        self._log_handle = self._log_path.open("w", encoding="utf-8", errors="replace")
        try:
            self._process = subprocess.Popen(
                command, stdout=self._log_handle, stderr=subprocess.STDOUT,
                text=True, creationflags=0x08000000)
        except Exception:
            self._log_handle.close()
            self._log_handle = None
            raise
        self._timer = context.window_manager.event_timer_add(0.5, window=context.window)
        context.window_manager.modal_handler_add(self)
        context.workspace.status_text_set("AI rigging is running in the background - press Esc to cancel")
        self.report({"INFO"}, "AI rigging started; Blender will remain responsive")
        return {"RUNNING_MODAL"}

    def _finish_modal(self, context):
        if self._timer:
            context.window_manager.event_timer_remove(self._timer)
            self._timer = None
        if self._log_handle:
            self._log_handle.close()
            self._log_handle = None
        context.workspace.status_text_set(None)

    def modal(self, context, event):
        if event.type == "ESC":
            if self._process and self._process.poll() is None:
                self._process.terminate()
            self._finish_modal(context)
            self.report({"WARNING"}, "AI rigging cancelled")
            return {"CANCELLED"}
        if event.type != "TIMER" or not self._process or self._process.poll() is None:
            return {"PASS_THROUGH"}

        returncode = self._process.returncode
        self._finish_modal(context)
        if returncode != 0 or not self._output.is_file():
            detail = "TokenRig did not create an output file"
            if self._log_path and self._log_path.is_file():
                log_text = self._log_path.read_text(encoding="utf-8", errors="replace").strip()
                marker = next((line.split("HB_ERROR=", 1)[1].strip()
                               for line in reversed(log_text.splitlines()) if "HB_ERROR=" in line), None)
                detail = marker or log_text[-700:] or detail
            self.report({"ERROR"}, "AI rigging stopped: " + detail)
            return {"CANCELLED"}

        before = set(bpy.data.objects)
        bpy.ops.import_scene.gltf(filepath=str(self._output))
        imported = [obj for obj in bpy.data.objects if obj not in before]
        active = next((obj for obj in imported if obj.type == "ARMATURE"), imported[0] if imported else None)
        select_only(imported, active)
        self.report({"INFO"}, f"TokenRig AI rig complete: {self._output}")
        return {"FINISHED"}

        # Remove only objects previously managed by this workflow. The source
        # GLB on disk and every unrelated Blender object remain untouched.
        managed = bpy.data.collections.get(SOURCE_COLLECTION)
        if managed:
            for obj in list(managed.objects):
                bpy.data.objects.remove(obj, do_unlink=True)
            bpy.data.collections.remove(managed)
        for name in ("HB_Rigify_Guide", "HB_Rigify_Rig"):
            obj = bpy.data.objects.get(name)
            if obj:
                bpy.data.objects.remove(obj, do_unlink=True)

        context.scene.hb_rigify_glb = self.filepath
        stages = (
            ("import", bpy.ops.hyperbridge.import_trellis_glb),
            ("mesh preparation", bpy.ops.hyperbridge.prepare_trellis_mesh),
            ("human guide creation", bpy.ops.hyperbridge.add_rigify_guide),
            ("rig generation and binding", bpy.ops.hyperbridge.generate_and_bind),
        )
        for label, operation in stages:
            result = operation()
            if "FINISHED" not in result:
                self.report({"ERROR"}, f"Automatic {label} did not finish")
                return {"CANCELLED"}

        result = bpy.ops.hyperbridge.add_motion_pack()
        if "FINISHED" not in result:
            self.report({"ERROR"}, "The character was rigged, but the motion pack could not be added")
            return {"CANCELLED"}

        output = Path.home() / "Downloads" / f"{Path(self.filepath).stem} Rigged.glb"
        result = bpy.ops.hyperbridge.export_rigged_glb(filepath=str(output))
        if "FINISHED" not in result:
            self.report({"ERROR"}, "The rig was created, but automatic GLB export failed")
            return {"CANCELLED"}
        self.report({"INFO"}, f"Automatic rig complete: {output}")
        return {"FINISHED"}


class HB_OT_import_trellis_glb(bpy.types.Operator):
    bl_idname = "hyperbridge.import_trellis_glb"
    bl_label = "1 - Import Trellis GLB"
    bl_description = "Import a textured GLB exported by Trellis 2"

    def execute(self, context):
        filepath = bpy.path.abspath(context.scene.hb_rigify_glb)
        if not filepath.lower().endswith(".glb") or not Path(filepath).is_file():
            self.report({"ERROR"}, "Choose an existing .glb file first")
            return {"CANCELLED"}
        before = set(bpy.data.objects)
        bpy.ops.import_scene.gltf(filepath=filepath)
        imported = [obj for obj in bpy.data.objects if obj not in before]
        meshes = [obj for obj in imported if obj.type == "MESH"]
        if not meshes:
            self.report({"ERROR"}, "The GLB did not contain a mesh")
            return {"CANCELLED"}
        collection = bpy.data.collections.get(SOURCE_COLLECTION) or bpy.data.collections.new(SOURCE_COLLECTION)
        if context.scene.collection.children.get(collection.name) is None:
            context.scene.collection.children.link(collection)
        for obj in imported:
            for owner in list(obj.users_collection):
                owner.objects.unlink(obj)
            collection.objects.link(obj)
        select_only(meshes, meshes[0])
        self.report({"INFO"}, f"Imported {len(meshes)} Trellis mesh object(s)")
        return {"FINISHED"}


class HB_OT_prepare_trellis_mesh(bpy.types.Operator):
    bl_idname = "hyperbridge.prepare_trellis_mesh"
    bl_label = "2 - Prepare Character"
    bl_description = "Center, ground, scale, smooth, and optionally reduce the imported mesh"

    def execute(self, context):
        meshes = source_meshes()
        if not meshes:
            self.report({"ERROR"}, "Import a Trellis GLB first")
            return {"CANCELLED"}
        select_only(meshes, meshes[0])
        bpy.ops.object.transform_apply(location=False, rotation=True, scale=True)
        points = [obj.matrix_world @ Vector(corner) for obj in meshes for corner in obj.bound_box]
        low = [min(point[i] for point in points) for i in range(3)]
        high = [max(point[i] for point in points) for i in range(3)]
        height = max(0.001, high[2] - low[2])
        scale = context.scene.hb_rigify_height / height
        center_x, center_y = (low[0] + high[0]) / 2, (low[1] + high[1]) / 2
        for obj in meshes:
            obj.location.x = (obj.location.x - center_x) * scale
            obj.location.y = (obj.location.y - center_y) * scale
            obj.location.z = (obj.location.z - low[2]) * scale
            obj.scale *= scale
        select_only(meshes, meshes[0])
        bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
        for obj in meshes:
            for polygon in obj.data.polygons:
                polygon.use_smooth = True
            if context.scene.hb_rigify_reduce and len(obj.data.polygons) > context.scene.hb_rigify_faces:
                modifier = obj.modifiers.new("HyperBridge - Animation mesh", "DECIMATE")
                modifier.ratio = max(0.02, context.scene.hb_rigify_faces / len(obj.data.polygons))
                context.view_layer.objects.active = obj
                bpy.ops.object.modifier_apply(modifier=modifier.name)
        self.report({"INFO"}, "Character prepared; verify that it faces forward and limbs are separated")
        return {"FINISHED"}


class HB_OT_add_rigify_guide(bpy.types.Operator):
    bl_idname = "hyperbridge.add_rigify_guide"
    bl_label = "3 - Add Human Rig Guide"
    bl_description = "Add and approximately size a Rigify human metarig"

    def execute(self, context):
        meshes = source_meshes()
        if not meshes:
            self.report({"ERROR"}, "Prepare a Trellis character first")
            return {"CANCELLED"}
        try:
            bpy.ops.preferences.addon_enable(module="rigify")
        except Exception as error:
            self.report({"ERROR"}, f"Rigify is unavailable in this Blender installation: {error}")
            return {"CANCELLED"}
        old = set(bpy.data.objects)
        bpy.ops.object.armature_human_metarig_add()
        metarig = next((obj for obj in bpy.data.objects if obj not in old and obj.type == "ARMATURE"), None)
        if not metarig:
            self.report({"ERROR"}, "Blender did not create the Rigify human guide")
            return {"CANCELLED"}
        metarig.name = "HB_Rigify_Guide"
        context.view_layer.update()
        if metarig.dimensions.z > 0:
            metarig.scale *= context.scene.hb_rigify_height / metarig.dimensions.z
            bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
        metarig.show_in_front = True
        select_only([metarig], metarig)
        self.report({"INFO"}, "Guide added. Move its joints into the character before generating the rig")
        return {"FINISHED"}


class HB_OT_generate_and_bind(bpy.types.Operator):
    bl_idname = "hyperbridge.generate_and_bind"
    bl_label = "4 - Generate Rig & Bind"
    bl_description = "Generate the Rigify controls and bind the Trellis mesh with automatic weights"

    def execute(self, context):
        metarig = bpy.data.objects.get("HB_Rigify_Guide")
        meshes = source_meshes()
        if not metarig or not meshes:
            self.report({"ERROR"}, "Import the GLB and add the Rigify guide first")
            return {"CANCELLED"}
        armatures_before = {obj for obj in bpy.data.objects if obj.type == "ARMATURE"}
        select_only([metarig], metarig)
        bpy.ops.object.mode_set(mode="OBJECT")
        try:
            bpy.ops.pose.rigify_generate()
        except Exception as error:
            self.report({"ERROR"}, f"Rigify could not generate the rig: {error}")
            return {"CANCELLED"}
        rig = next((obj for obj in bpy.data.objects if obj.type == "ARMATURE" and obj not in armatures_before), None)
        if not rig:
            rig = bpy.data.objects.get("rig")
        if not rig:
            self.report({"ERROR"}, "The generated Rigify armature was not found")
            return {"CANCELLED"}
        rig.name = "HB_Rigify_Rig"
        select_only(meshes + [rig], rig)
        try:
            bpy.ops.object.parent_set(type="ARMATURE_AUTO")
        except Exception as error:
            self.report({"WARNING"}, f"Heat weights were unavailable; using envelope weights: {error}")

        deform_bones = {bone.name for bone in rig.data.bones if bone.use_deform}

        def is_skinned(mesh):
            deform_group_indices = {group.index for group in mesh.vertex_groups if group.name in deform_bones}
            has_armature = any(mod.type == "ARMATURE" and mod.object == rig for mod in mesh.modifiers)
            has_weights = any(
                assignment.group in deform_group_indices and assignment.weight > 0
                for vertex in mesh.data.vertices
                for assignment in vertex.groups
            )
            return has_armature and has_weights

        if not all(is_skinned(mesh) for mesh in meshes):
            for mesh in meshes:
                mesh.parent = None
                for modifier in list(mesh.modifiers):
                    if modifier.type == "ARMATURE":
                        mesh.modifiers.remove(modifier)
                mesh.vertex_groups.clear()
            select_only(meshes + [rig], rig)
            try:
                bpy.ops.object.parent_set(type="ARMATURE_ENVELOPE")
            except Exception as error:
                self.report({"ERROR"}, f"Rig generated, but fallback binding failed: {error}")
                return {"CANCELLED"}
        if not all(is_skinned(mesh) for mesh in meshes):
            self.report({"ERROR"}, "Rig generated, but Blender could not create verified skin weights for this mesh")
            return {"CANCELLED"}
        self.report({"INFO"}, "Rig generated and bound. Test poses and correct any weak weights")
        return {"FINISHED"}


class HB_OT_export_rigged_glb(bpy.types.Operator):
    bl_idname = "hyperbridge.export_rigged_glb"
    bl_label = "5 - Export Rigged GLB"
    bl_description = "Export the prepared mesh and generated armature as one GLB"

    filepath: StringProperty(subtype="FILE_PATH")
    filename_ext = ".glb"

    def invoke(self, context, event):
        self.filepath = str(Path.home() / "Downloads" / "Rigged Character.glb")
        context.window_manager.fileselect_add(self)
        return {"RUNNING_MODAL"}

    def execute(self, context):
        rig = bpy.data.objects.get("HB_Rigify_Rig")
        meshes = source_meshes()
        if not rig or not meshes:
            self.report({"ERROR"}, "Generate and bind the rig first")
            return {"CANCELLED"}
        select_only(meshes + [rig], rig)
        bpy.ops.export_scene.gltf(filepath=self.filepath, export_format="GLB", use_selection=True,
                                  export_skins=True, export_animations=True,
                                  export_animation_mode="ACTIONS", export_bake_animation=True)
        self.report({"INFO"}, f"Rigged GLB saved to {self.filepath}")
        return {"FINISHED"}


class HB_PT_rigify_workflow(bpy.types.Panel):
    bl_label = "HyperBridge - Rigify"
    bl_idname = "HB_PT_rigify_workflow"
    bl_space_type = "VIEW_3D"
    bl_region_type = "UI"
    bl_category = "Rigify"

    def draw(self, context):
        layout = self.layout
        intro = layout.box()
        intro.label(text="Trellis GLB to animated character", icon="ARMATURE_DATA")
        intro.label(text="Best results: upright human, A/T pose, separated limbs")
        automatic = layout.box()
        automatic.label(text="Automatic workflow", icon="PLAY")
        automatic.operator("hyperbridge.auto_rig_trellis_glb", icon="ARMATURE_DATA")
        automatic.label(text="The rigged GLB is saved to Downloads.", icon="CHECKMARK")
        layout.separator()
        layout.label(text="Manual corrections", icon="TOOL_SETTINGS")
        layout.prop(context.scene, "hb_rigify_glb", text="Trellis GLB")
        layout.operator("hyperbridge.import_trellis_glb", icon="IMPORT")
        prep = layout.box()
        prep.prop(context.scene, "hb_rigify_height")
        prep.prop(context.scene, "hb_rigify_reduce")
        if context.scene.hb_rigify_reduce:
            prep.prop(context.scene, "hb_rigify_faces")
        prep.operator("hyperbridge.prepare_trellis_mesh", icon="MODIFIER")
        layout.operator("hyperbridge.add_rigify_guide", icon="OUTLINER_OB_ARMATURE")
        layout.label(text="Fit shoulders, elbows, wrists, hips, knees and ankles.", icon="INFO")
        layout.operator("hyperbridge.generate_and_bind", icon="ARMATURE_DATA")
        layout.operator("hyperbridge.add_motion_pack", icon="ACTION")
        layout.label(text="Pose-test before export; adjust Weight Paint if needed.", icon="INFO")
        layout.operator("hyperbridge.export_rigged_glb", icon="EXPORT")


CLASSES = (HB_OT_add_motion_pack, HB_OT_auto_rig_trellis_glb, HB_OT_import_trellis_glb, HB_OT_prepare_trellis_mesh, HB_OT_add_rigify_guide,
           HB_OT_generate_and_bind, HB_OT_export_rigged_glb, HB_PT_rigify_workflow)


def register():
    for cls in CLASSES:
        bpy.utils.register_class(cls)
    bpy.types.Scene.hb_rigify_glb = StringProperty(name="Trellis GLB", subtype="FILE_PATH")
    bpy.types.Scene.hb_rigify_height = bpy.props.FloatProperty(name="Character height", default=1.75, min=0.2, max=5.0, unit="LENGTH")
    bpy.types.Scene.hb_rigify_reduce = BoolProperty(name="Reduce dense Trellis mesh", default=True)
    bpy.types.Scene.hb_rigify_faces = IntProperty(name="Target faces per mesh", default=100000, min=10000, max=1000000)


def unregister():
    for name in ("hb_rigify_glb", "hb_rigify_height", "hb_rigify_reduce", "hb_rigify_faces"):
        if hasattr(bpy.types.Scene, name):
            delattr(bpy.types.Scene, name)
    for cls in reversed(CLASSES):
        bpy.utils.unregister_class(cls)


if __name__ == "__main__":
    register()

