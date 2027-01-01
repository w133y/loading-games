package com.w1z4r_d.loadinggames.mixin;

import com.mojang.blaze3d.platform.InputConstants;
import com.w1z4r_d.loadinggames.games.LoadingGames;
import net.minecraft.client.KeyboardHandler;
import net.minecraft.client.input.KeyEvent;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * Keys for the panel are not for the game. After Tab it would even select its first button, and one
 * more Space at the end of the loading would press it.
 */
@Mixin(KeyboardHandler.class)
abstract class KeyboardHandlerMixin {
    @Inject(method = "keyPress", at = @At("HEAD"), cancellable = true)
    private void loadinggames$ignore(long window, int action, KeyEvent event, CallbackInfo info) {
        if (action != InputConstants.RELEASE && LoadingGames.takesKeysOfGame()) {
            info.cancel();
        }
    }
}
