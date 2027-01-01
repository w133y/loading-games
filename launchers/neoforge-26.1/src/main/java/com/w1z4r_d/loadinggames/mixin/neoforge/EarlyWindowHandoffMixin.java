package com.w1z4r_d.loadinggames.mixin.neoforge;

import com.w1z4r_d.loadinggames.games.LoadingGames;
import net.neoforged.fml.loading.EarlyLoadingScreenController;
import net.neoforged.neoforge.client.loading.earlydisplay.EarlyWindowHandoff;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * NeoForge shows the window of Minecraft long before Minecraft itself does it, and goes on loading
 * mods in there.
 */
@Mixin(EarlyWindowHandoff.class)
abstract class EarlyWindowHandoffMixin {
    @Inject(method = "completeWindowHandoff", at = @At("RETURN"))
    private static void loadinggames$windowShown(CallbackInfo info) {
        LoadingGames.windowShown();
        // Under Wayland the panel is a part of the window and can only appear together with the next
        // picture in it, which may take a while.
        var loadingScreen = EarlyLoadingScreenController.current();
        if (loadingScreen != null) {
            loadingScreen.periodicTick();
        }
    }
}
