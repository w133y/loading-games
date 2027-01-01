package com.w1z4r_d.loadinggames.mixin;

import com.mojang.blaze3d.platform.Window;
import com.w1z4r_d.loadinggames.GameLauncher;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(Window.class)
abstract class WindowMixin {
    @Inject(method = "<init>", at = @At("RETURN"))
    private void loadinggames$start(CallbackInfo info) {
        GameLauncher.windowShown();
    }
}
