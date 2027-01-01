// Lets versions with OpenGL start on a Mac without a graphics card, like the ones of GitHub. GLFW only
// accepts accelerated drawing and asks for it first, so that wish is left out. For tools/smoke.py,
// not a part of the mod.

#import <AppKit/AppKit.h>
#import <objc/runtime.h>

@implementation NSOpenGLPixelFormat (Software)

- (instancetype)initWithAnyRenderer:(const NSOpenGLPixelFormatAttribute *)attributes {
    // The methods are swapped, so this is the original one.
    return [self initWithAnyRenderer:attributes + (attributes[0] == NSOpenGLPFAAccelerated)];
}

+ (void)load {
    method_exchangeImplementations(class_getInstanceMethod(self, @selector(initWithAttributes:)),
                                   class_getInstanceMethod(self, @selector(initWithAnyRenderer:)));
}

@end
