package com.w1z4r_d.loadinggames.mixin;

import com.w1z4r_d.loadinggames.games.LoadingGames;
import net.minecraft.client.KeyboardHandler;
import net.minecraft.client.input.KeyEvent;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * Keys for the panel are not for the game. After Tab, and since 26.4 after Space, it would even select
 * the first button of its title screen, and one more Space at the end of the loading would press it.
 * Letting go of a key is enough for that.
 */
@Mixin(KeyboardHandler.class)
abstract class KeyboardHandlerMixin {
    @Inject(method = "keyPress", at = @At("HEAD"), cancellable = true)
    private void loadinggames$ignore(long window, int action, KeyEvent event, CallbackInfo info) {
        if (LoadingGames.takesKeysOfGame()) {
            info.cancel();
        }
    }
}
