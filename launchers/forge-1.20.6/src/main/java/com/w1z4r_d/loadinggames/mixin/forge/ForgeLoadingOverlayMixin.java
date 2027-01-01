package com.w1z4r_d.loadinggames.mixin.forge;

import com.w1z4r_d.loadinggames.GameLauncher;
import net.minecraftforge.client.loading.ForgeLoadingOverlay;
import org.objectweb.asm.Opcodes;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Until 1.21.1 Forge has its own copy of what LoadingOverlayMixin looks for. */
@Mixin(ForgeLoadingOverlay.class)
abstract class ForgeLoadingOverlayMixin {
    @Inject(method = "render", at = @At(value = "FIELD", opcode = Opcodes.PUTFIELD, shift = At.Shift.AFTER,
            target = "Lnet/minecraftforge/client/loading/ForgeLoadingOverlay;fadeOutStart:J"))
    private void loadinggames$finish(CallbackInfo info) {
        GameLauncher.loadingFinished();
    }
}
