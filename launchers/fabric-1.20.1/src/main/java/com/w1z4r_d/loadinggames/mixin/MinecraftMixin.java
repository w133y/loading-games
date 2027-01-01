package com.w1z4r_d.loadinggames.mixin;

import com.w1z4r_d.loadinggames.LoadingGamesClient;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.Screen;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(Minecraft.class)
abstract class MinecraftMixin {
    @Shadow public Screen screen;

    @Inject(method = "setScreen", at = @At("HEAD"))
    private void loadinggames$leave(Screen next, CallbackInfo info) {
        if (screen != null && screen != next) {
            LoadingGamesClient.screenClosed(screen);
        }
    }

    @Inject(method = "tick", at = @At("RETURN"))
    private void loadinggames$tick(CallbackInfo info) {
        LoadingGamesClient.tick();
    }
}
