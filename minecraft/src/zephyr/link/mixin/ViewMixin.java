package zephyr.link.mixin;

import net.minecraft.client.Camera;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyVariable;
import zephyr.link.View;

@Mixin(Camera.class)
public abstract class ViewMixin {
    @ModifyVariable(method = "setRotation(FF)V", at = @At("HEAD"), argsOnly = true, ordinal = 0)
    private float zephyr$yaw(float yaw) {
        return View.yaw(yaw);
    }

    @ModifyVariable(method = "setRotation(FF)V", at = @At("HEAD"), argsOnly = true, ordinal = 1)
    private float zephyr$pitch(float pitch) {
        return View.pitch(pitch);
    }
}
