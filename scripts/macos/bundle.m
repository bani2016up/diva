// Build-time helpers only. The installed application contains no Objective-C shim.
#import <Foundation/Foundation.h>
#import <CoreGraphics/CoreGraphics.h>
#import <ImageIO/ImageIO.h>
#include <stdio.h>
#include <sys/stat.h>

static bool drawIcon(NSString *file, int size) {
    CGColorSpaceRef colors = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef ctx = CGBitmapContextCreate(NULL, size, size, 8, size * 4, colors,
                                           (CGBitmapInfo)kCGImageAlphaPremultipliedLast);
    CGColorSpaceRelease(colors);
    if (!ctx) return false;
    CGContextScaleCTM(ctx, size / 1024., size / 1024.);
    CGPathRef tile = CGPathCreateWithRoundedRect(CGRectMake(96, 96, 832, 832), 184, 184, NULL);
    CGContextSetRGBFillColor(ctx, 26./255., 27./255., 30./255., 1.);
    CGContextAddPath(ctx, tile);
    CGContextFillPath(ctx);
    CGPathRelease(tile);

    // The six centered strokes of mockup/index.html's Signals glyph.
    const int heights[] = {4, 12, 18, 8, 14, 6};
    CGContextTranslateCTM(ctx, 512, 512);
    CGContextScaleCTM(ctx, 27, 27);
    CGContextSetRGBStrokeColor(ctx, 1., 133./255., 78./255., 1.);
    CGContextSetLineCap(ctx, kCGLineCapRound);
    CGContextSetLineWidth(ctx, 1.8);
    for (int i = 0; i < 6; ++i) {
        CGContextMoveToPoint(ctx, 4 * i - 10, -heights[i] / 2.);
        CGContextAddLineToPoint(ctx, 4 * i - 10, heights[i] / 2.);
    }
    CGContextStrokePath(ctx);

    CGImageRef image = CGBitmapContextCreateImage(ctx);
    CGContextRelease(ctx);
    NSURL *url = [NSURL fileURLWithPath:file];
    CGImageDestinationRef dest = CGImageDestinationCreateWithURL(
        (__bridge CFURLRef)url, CFSTR("public.png"), 1, NULL);
    if (!dest || !image) {
        if (dest) CFRelease(dest);
        if (image) CGImageRelease(image);
        return false;
    }
    CGImageDestinationAddImage(dest, image, NULL);
    bool wrote = CGImageDestinationFinalize(dest);
    CFRelease(dest);
    CGImageRelease(image);
    return wrote;
}

static int iconSet(NSString *directory) {
    const int sizes[] = {16, 32, 128, 256, 512};
    for (int i = 0; i < 5; ++i) {
        int n = sizes[i];
        for (int scale = 1; scale <= 2; ++scale) {
            NSString *name = [NSString stringWithFormat:@"icon_%dx%d%@.png",
                              n, n, scale == 1 ? @"" : @"@2x"];
            if (!drawIcon([directory stringByAppendingPathComponent:name], n * scale)) return 1;
        }
    }
    return 0;
}

static int publish(const char *staged, const char *destination) {
    struct stat status;
    unsigned flag = RENAME_EXCL;
    if (lstat(destination, &status) == 0) {
        NSString *file = [@(destination) stringByAppendingPathComponent:@"Contents/Info.plist"];
        NSDictionary *info = [NSDictionary dictionaryWithContentsOfFile:file];
        if (!S_ISDIR(status.st_mode) || ![info[@"CFBundleIdentifier"] isEqual:@"com.diva.music"]
            || ![info[@"DivaLocalBuild"] isEqual:@YES]) {
            fprintf(stderr, "Preserving unmanaged destination %s\n", destination);
            return 1;
        }
        // Both directories are on the same volume. The old signed app moves
        // into the script's staging directory only when this swap succeeds.
        flag = RENAME_SWAP;
    } else if (errno != ENOENT) {
        perror("checking destination");
        return 1;
    }
    if (renamex_np(staged, destination, flag) != 0) {
        perror("publishing Diva");
        return 1;
    }
    return 0;
}

int main(int argc, const char *argv[]) {
    @autoreleasepool {
        if (argc == 3 && !strcmp(argv[1], "icon")) return iconSet(@(argv[2]));
        if (argc == 4 && !strcmp(argv[1], "publish")) return publish(argv[2], argv[3]);
        return 2;
    }
}
