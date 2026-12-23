import bpy
import itertools
import math
import sys
from pathlib import Path
from mathutils import Quaternion, Vector


def arguments():
    args = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    if len(args) != 2:
        raise RuntimeError("Expected input and output GLB paths")
    return Path(args[0]), Path(args[1])


def chain(start):
    result = [start]
    current = start
    while len(current.children) == 1:
        current = current.children[0]
        result.append(current)
    return result


def infer_humanoid(armature):
    bones = list(armature.data.bones)
    # TokenRig currently emits at least two valid humanoid layouts. In the
    # compact layout the legs are direct children of the root. In the extended
    # layout the torso and a pelvis/leg subtree are siblings under a shared
    # root. Identify the paired limb chains geometrically instead of requiring
    # either exact hierarchy.
    splits = []
    for bone in bones:
        eligible = [(child, chain(child)) for child in bone.children if len(chain(child)) >= 3]
        pairs = []
        for (left, left_chain), (right, right_chain) in itertools.combinations(eligible, 2):
            left_x = left.head_local.x - bone.head_local.x
            right_x = right.head_local.x - bone.head_local.x
            if left_x * right_x < 0 and abs(left_x - right_x) > 0.02:
                symmetry = abs(abs(left_x) - abs(right_x))
                pairs.append((symmetry, left_chain, right_chain))
        if pairs:
            _, first, second = min(pairs, key=lambda item: item[0])
            splits.append((bone, sorted((first, second), key=lambda item: item[0].head_local.x)))

    if len(splits) < 2:
        raise RuntimeError("TokenRig did not produce recognizable paired arm and leg chains")
    chest, arms = max(splits, key=lambda item: item[0].head_local.z)
    hips, legs = min((item for item in splits if item[0] != chest),
                      key=lambda item: item[0].head_local.z)

    arm_roots = {arms[0][0], arms[1][0]}
    neck_options = [child for child in chest.children if child not in arm_roots]
    if not neck_options:
        raise RuntimeError("TokenRig neck chain could not be identified")
    neck_start = min(neck_options, key=lambda bone: abs(bone.head_local.x - chest.head_local.x))
    neck = [neck_start]
    current = neck_start
    while current.children:
        current = min(current.children,
                      key=lambda bone: (abs(bone.head_local.x - chest.head_local.x),
                                        -bone.head_local.z))
        neck.append(current)
    spine_start = chest.parent if chest.parent else chest
    if min(map(len, arms + legs)) < 3:
        raise RuntimeError("TokenRig limb chains are incomplete")

    semantic = {
        "hips": hips,
        "spine": spine_start,
        "chest": chest,
        "neck": neck[0],
        "head": neck[-1],
        "upper_arm.L": arms[0][0], "forearm.L": arms[0][1], "hand.L": arms[0][-1],
        "upper_arm.R": arms[1][0], "forearm.R": arms[1][1], "hand.R": arms[1][-1],
        "thigh.L": legs[0][0], "shin.L": legs[0][1], "foot.L": legs[0][-1],
        "thigh.R": legs[1][0], "shin.R": legs[1][1], "foot.R": legs[1][-1],
    }
    for name, bone in semantic.items():
        bone.name = name
    return semantic


def add_motions(armature, semantic):
    # Discard animation data from a previously processed GLB so rerunning the
    # workflow never stacks old NLA tracks on top of the new motion pack.
    armature.animation_data_clear()
    armature.animation_data_create()

    def pose_bone(name):
        return armature.pose.bones[semantic[name].name]

    def local_axis(name, world_axis):
        bone = semantic[name]
        axis = bone.matrix_local.to_3x3().inverted() @ Vector(world_axis)
        return axis.normalized()

    axes = {name: local_axis(name, (1, 0, 0)) for name in semantic}
    y_axes = {name: local_axis(name, (0, 1, 0)) for name in semantic}
    z_axes = {name: local_axis(name, (0, 0, 1)) for name in semantic}

    wave_bone = semantic["upper_arm.R"]
    wave_direction = (wave_bone.tail_local - wave_bone.head_local).normalized()
    wave_target_angle = 0.0 if wave_direction.x >= 0 else math.pi
    wave_shoulder_angle = math.atan2(wave_direction.z, wave_direction.x) - wave_target_angle
    wave_forearm = semantic["forearm.R"]
    wave_forearm_direction = (wave_forearm.tail_local - wave_forearm.head_local).normalized()
    rest_elbow_angle = math.acos(max(-1.0, min(1.0, wave_direction.dot(wave_forearm_direction))))
    wave_elbow_angle = -(math.radians(90) + rest_elbow_angle)

    # Keep the default pack deliberately conservative. Trellis characters are
    # often short, stylized, or have limbs close to the torso; large rotations
    # make otherwise usable learned weights collapse or self-intersect.
    clips = {
        "Idle": (48, [(1, {}), (24, {"chest": ("x", 1)}), (48, {})]),
        "Walk": (33, [
            (1, {"thigh.L": ("x", 9), "thigh.R": ("x", -9), "shin.L": ("x", 3), "shin.R": ("x", 10),
                 "upper_arm.L": ("x", -5), "upper_arm.R": ("x", 5), "forearm.L": ("x", -4), "forearm.R": ("x", -4)}),
            (9, {"shin.L": ("x", 9), "shin.R": ("x", 4)}),
            (17, {"thigh.L": ("x", -9), "thigh.R": ("x", 9), "shin.L": ("x", 10), "shin.R": ("x", 3),
                  "upper_arm.L": ("x", 5), "upper_arm.R": ("x", -5), "forearm.L": ("x", -4), "forearm.R": ("x", -4)}),
            (25, {"shin.L": ("x", 4), "shin.R": ("x", 9)}),
            (33, {"thigh.L": ("x", 9), "thigh.R": ("x", -9), "shin.L": ("x", 3), "shin.R": ("x", 10),
                  "upper_arm.L": ("x", -5), "upper_arm.R": ("x", 5), "forearm.L": ("x", -4), "forearm.R": ("x", -4)}),
        ]),
        "Run": (25, [
            (1, {"thigh.L": ("x", 15), "thigh.R": ("x", -13), "shin.L": ("x", 6), "shin.R": ("x", 20),
                 "upper_arm.L": ("x", -10), "upper_arm.R": ("x", 10), "forearm.L": ("x", -12), "forearm.R": ("x", -12), "chest": ("x", 2)}),
            (7, {"shin.L": ("x", 17), "shin.R": ("x", 9), "chest": ("x", 1)}),
            (13, {"thigh.L": ("x", -13), "thigh.R": ("x", 15), "shin.L": ("x", 20), "shin.R": ("x", 6),
                  "upper_arm.L": ("x", 10), "upper_arm.R": ("x", -10), "forearm.L": ("x", -12), "forearm.R": ("x", -12), "chest": ("x", 2)}),
            (19, {"shin.L": ("x", 9), "shin.R": ("x", 17), "chest": ("x", 1)}),
            (25, {"thigh.L": ("x", 15), "thigh.R": ("x", -13), "shin.L": ("x", 6), "shin.R": ("x", 20),
                  "upper_arm.L": ("x", -10), "upper_arm.R": ("x", 10), "forearm.L": ("x", -12), "forearm.R": ("x", -12), "chest": ("x", 2)}),
        ]),
        "Wave": (60, [
            (1, {"upper_arm.R": ("wave_shoulder",), "forearm.R": ("wave_elbow", 0)}),
            (15, {"upper_arm.R": ("wave_shoulder",), "forearm.R": ("wave_elbow", 18)}),
            (30, {"upper_arm.R": ("wave_shoulder",), "forearm.R": ("wave_elbow", -18)}),
            (45, {"upper_arm.R": ("wave_shoulder",), "forearm.R": ("wave_elbow", 18)}),
            (60, {"upper_arm.R": ("wave_shoulder",), "forearm.R": ("wave_elbow", 0)}),
        ]),
        "Dance": (49, [
            (1, {"chest": ("z", -5), "upper_arm.L": ("z", -16), "upper_arm.R": ("z", 10), "thigh.L": ("x", 5)}),
            (13, {"chest": ("z", 5), "upper_arm.L": ("z", -10), "upper_arm.R": ("z", 16), "thigh.R": ("x", 5)}),
            (25, {"chest": ("z", -5), "upper_arm.L": ("z", -16), "upper_arm.R": ("z", 10), "thigh.L": ("x", 5)}),
            (37, {"chest": ("z", 5), "upper_arm.L": ("z", -10), "upper_arm.R": ("z", 16), "thigh.R": ("x", 5)}),
            (49, {"chest": ("z", -5), "upper_arm.L": ("z", -16), "upper_arm.R": ("z", 10), "thigh.L": ("x", 5)}),
        ]),
    }

    animated_names = {name for _, frames in clips.values() for _, pose in frames for name in pose}
    for clip_name, (end_frame, frames) in clips.items():
        old = bpy.data.actions.get(clip_name)
        if old:
            bpy.data.actions.remove(old)
        action = bpy.data.actions.new(clip_name)
        armature.animation_data.action = action
        for frame, rotations in frames:
            for name in animated_names:
                pbone = pose_bone(name)
                rotation = rotations.get(name, ("x", 0))
                pbone.rotation_mode = "QUATERNION"
                if rotation[0] == "wave_shoulder":
                    pbone.rotation_quaternion = Quaternion(y_axes[name], wave_shoulder_angle)
                elif rotation[0] == "wave_elbow":
                    pbone.rotation_quaternion = (
                        Quaternion(y_axes[name], wave_elbow_angle) @
                        Quaternion(z_axes[name], math.radians(rotation[1])))
                elif rotation[0] == "xz":
                    pbone.rotation_quaternion = (
                        Quaternion(axes[name], math.radians(rotation[1])) @
                        Quaternion(z_axes[name], math.radians(rotation[2])))
                elif rotation[0] == "yz":
                    pbone.rotation_quaternion = (
                        Quaternion(y_axes[name], math.radians(rotation[1])) @
                        Quaternion(z_axes[name], math.radians(rotation[2])))
                else:
                    axis = axes[name] if rotation[0] == "x" else z_axes[name]
                    pbone.rotation_quaternion = Quaternion(axis, math.radians(rotation[1]))
                pbone.keyframe_insert(data_path="rotation_quaternion", frame=frame, group=pbone.name)
        action.frame_start = 1
        action.frame_end = end_frame
    armature.animation_data.action = bpy.data.actions["Idle"]


def validate_skin_eligibility(semantic):
    """Reject shoulder animation when learned arm weights bleed into the torso."""
    meshes = [obj for obj in bpy.context.scene.objects if obj.type == "MESH"]
    failures = []
    metrics = []
    for side in ("L", "R"):
        arm_names = (semantic[f"upper_arm.{side}"].name, semantic[f"forearm.{side}"].name)
        torso_names = tuple(semantic[name].name for name in ("hips", "spine", "chest", "neck"))
        arm_count = overlap_count = strong_overlap = 0
        for obj in meshes:
            groups = {group.name: group.index for group in obj.vertex_groups}
            arm_indices = {groups[name] for name in arm_names if name in groups}
            torso_indices = {groups[name] for name in torso_names if name in groups}
            if not arm_indices or not torso_indices:
                continue
            for vertex in obj.data.vertices:
                weights = {entry.group: entry.weight for entry in vertex.groups}
                arm_weight = sum(weights.get(index, 0.0) for index in arm_indices)
                torso_weight = sum(weights.get(index, 0.0) for index in torso_indices)
                if arm_weight >= 0.15:
                    arm_count += 1
                    if torso_weight >= 0.15:
                        overlap_count += 1
                    if arm_weight >= 0.30 and torso_weight >= 0.30:
                        strong_overlap += 1
        if arm_count < 100:
            failures.append(f"{side} arm has too little weighted geometry")
            continue
        overlap_ratio = overlap_count / arm_count
        strong_ratio = strong_overlap / arm_count
        metrics.append(f"{side}:{overlap_ratio:.3f}/{strong_ratio:.3f}")
        if overlap_ratio > 0.18 or strong_ratio > 0.06:
            failures.append(f"{side} arm shares too much skin with the torso")
    print("HB_SKIN_OVERLAP=" + ",".join(metrics))
    if failures:
        message = (
            "Full shoulder motion is unsafe: " + "; ".join(failures) + ". "
            "Regenerate the source character in an A-pose or T-pose with visible space "
            "between both arms and the torso, then run AI Auto Rig again."
        )
        print("HB_ERROR=" + message)
        raise RuntimeError(message)


def validate_motions(armature):
    meshes = [obj for obj in bpy.context.scene.objects if obj.type == "MESH"]
    if not meshes:
        raise RuntimeError("The rigged character has no mesh to validate")

    def sample(frame):
        bpy.context.scene.frame_set(frame)
        depsgraph = bpy.context.evaluated_depsgraph_get()
        depsgraph.update()
        points = []
        for obj in meshes:
            evaluated = obj.evaluated_get(depsgraph)
            evaluated_mesh = evaluated.to_mesh()
            step = max(1, len(evaluated_mesh.vertices) // 750)
            points.extend((evaluated.matrix_world @ evaluated_mesh.vertices[index].co).copy()
                          for index in range(0, len(evaluated_mesh.vertices), step))
            evaluated.to_mesh_clear()
        return points

    results = []
    for name in ("Idle", "Walk", "Run", "Wave", "Dance"):
        action = bpy.data.actions.get(name)
        if not action:
            raise RuntimeError(f"The {name} motion was not created")
        armature.animation_data.action = action
        start, end = int(action.frame_start), int(action.frame_end)
        span = end - start
        frames = sorted({start, start + span // 4, start + span // 2,
                         start + (3 * span) // 4, end})
        samples = [sample(frame) for frame in frames]
        origin = samples[0]
        if not origin or any(len(points) != len(origin) for points in samples):
            raise RuntimeError(f"The {name} motion could not be evaluated")
        low = Vector((min(point.x for point in origin), min(point.y for point in origin), min(point.z for point in origin)))
        high = Vector((max(point.x for point in origin), max(point.y for point in origin), max(point.z for point in origin)))
        diagonal = max((high - low).length, 0.000001)
        displacement = max((points[index] - origin[index]).length
                           for points in samples[1:] for index in range(len(origin)))
        ratio = displacement / diagonal
        if displacement <= 0.000001:
            raise RuntimeError(f"The {name} motion does not deform the character")
        if ratio > 0.45:
            raise RuntimeError(f"The {name} motion exceeds the safe deformation limit")
        results.append(f"{name}:{ratio:.3f}")
    armature.animation_data.action = bpy.data.actions["Idle"]
    print("HB_MOTION_QA=" + ",".join(results))


def main():
    source, output = arguments()
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=str(source))
    armatures = [obj for obj in bpy.context.scene.objects if obj.type == "ARMATURE"]
    if len(armatures) != 1:
        raise RuntimeError("Expected exactly one TokenRig armature")
    armature = armatures[0]
    semantic = infer_humanoid(armature)
    validate_skin_eligibility(semantic)
    add_motions(armature, semantic)
    validate_motions(armature)
    bpy.ops.object.select_all(action="SELECT")
    bpy.ops.export_scene.gltf(filepath=str(output), export_format="GLB", use_selection=True,
                              export_skins=True, export_animations=True,
                              export_animation_mode="ACTIONS", export_bake_animation=True)
    print("HB_MOTION_PACK=" + ",".join(("Idle", "Walk", "Run", "Wave", "Dance")))


if __name__ == "__main__":
    main()
