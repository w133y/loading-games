package com.w1z4r_d.loadinggames.games;

/**
 * What the loading screen says about the loading.
 *
 * @param value  0..1, negative when the total is unknown
 * @param main   the main line of text
 * @param detail a second one, may be empty
 */
public record Progress(float value, String main, String detail) {}
