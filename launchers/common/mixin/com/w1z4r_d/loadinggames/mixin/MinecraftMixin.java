package com.w1z4r_d.loadinggames.mixin;

import com.w1z4r_d.loadinggames.LoadingGamesClient;
import com.w1z4r_d.loadinggames.games.LoadingGames;
import net.minecraft.client.Minecraft;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(Minecraft.class)
abstract class MinecraftMixin {
    @Inject(method = "tick", at = @At("RETURN"))
    private void loadinggames$tick(CallbackInfo info) {
        LoadingGamesClient.tick();
    }

    @Inject(method = "close", at = @At("HEAD"))
    private void loadinggames$close(CallbackInfo info) {
        LoadingGames.windowCloses();
    }
}
