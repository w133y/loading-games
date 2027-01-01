package com.w1z4r_d.loadinggames.mixin;

import com.mojang.blaze3d.platform.Window;
import com.w1z4r_d.loadinggames.GameLauncher;
import com.w1z4r_d.loadinggames.LoadingGamesClient;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(Window.class)
abstract class WindowMixin {
    /** All of them: 26.3 has two, and Minecraft does not use the first one. */
    @Inject(method = "<init>*", at = @At("RETURN"))
    private void loadinggames$constructed(CallbackInfo info) {
        if (LoadingGamesClient.windowConstructed((Window) (Object) this)) {
            GameLauncher.windowShown();
        }
    }

    /** Only 26.4 and newer have this method. */
    @Inject(method = "show", at = @At("RETURN"))
    private void loadinggames$shown(CallbackInfo info) {
        GameLauncher.windowShown();
    }
}
