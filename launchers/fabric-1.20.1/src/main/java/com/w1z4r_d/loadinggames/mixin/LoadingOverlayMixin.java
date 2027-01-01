package com.w1z4r_d.loadinggames.mixin;

import com.w1z4r_d.loadinggames.GameLauncher;
import net.minecraft.client.gui.screens.LoadingOverlay;
import org.objectweb.asm.Opcodes;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(LoadingOverlay.class)
abstract class LoadingOverlayMixin {
    @Shadow private float currentProgress;

    @Inject(method = "render", at = @At("HEAD"))
    private void loadinggames$progress(CallbackInfo info) {
        GameLauncher.setProgress(currentProgress);
    }

    /**
     * The panel has to fade out together with the loading screen. Right after this the title screen
     * is set up once more, and by then the icon has to know that the loading is over.
     */
    @Inject(method = "render", at = @At(value = "FIELD", opcode = Opcodes.PUTFIELD, shift = At.Shift.AFTER,
            target = "Lnet/minecraft/client/gui/screens/LoadingOverlay;fadeOutStart:J"))
    private void loadinggames$finish(CallbackInfo info) {
        GameLauncher.loadingFinished();
    }
}
