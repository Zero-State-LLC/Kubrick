#include <stdio.h>
#include <stdlib.h>
#include <stddef.h>
#include <jpeglib.h>
#include <setjmp.h>
#include <webp/decode.h>

struct kubrick_jpeg_error {
    struct jpeg_error_mgr pub;
    jmp_buf jump;
};

static void kubrick_jpeg_fail(j_common_ptr cinfo) {
    struct kubrick_jpeg_error *err = (struct kubrick_jpeg_error *)cinfo->err;
    longjmp(err->jump, 1);
}

int kubrick_decode_jpeg(const unsigned char *data, unsigned long len,
                        unsigned char **out, int *width, int *height) {
    struct jpeg_decompress_struct cinfo;
    struct kubrick_jpeg_error jerr;
    cinfo.err = jpeg_std_error(&jerr.pub);
    jerr.pub.error_exit = kubrick_jpeg_fail;
    if (setjmp(jerr.jump)) {
        jpeg_destroy_decompress(&cinfo);
        return 0;
    }
    jpeg_create_decompress(&cinfo);
    jpeg_mem_src(&cinfo, data, len);
    jpeg_read_header(&cinfo, TRUE);
    cinfo.out_color_space = JCS_RGB;
    jpeg_start_decompress(&cinfo);
    *width = (int)cinfo.output_width;
    *height = (int)cinfo.output_height;
    size_t row = (size_t)cinfo.output_width * (size_t)cinfo.output_components;
    unsigned char *pixels = (unsigned char *)malloc(row * cinfo.output_height);
    if (!pixels) {
        jpeg_destroy_decompress(&cinfo);
        return 0;
    }
    while (cinfo.output_scanline < cinfo.output_height) {
        unsigned char *line = pixels + row * cinfo.output_scanline;
        jpeg_read_scanlines(&cinfo, &line, 1);
    }
    jpeg_finish_decompress(&cinfo);
    jpeg_destroy_decompress(&cinfo);
    *out = pixels;
    return 1;
}

int kubrick_decode_webp(const unsigned char *data, size_t len,
                        unsigned char **out, int *width, int *height) {
    unsigned char *pixels = WebPDecodeRGB(data, len, width, height);
    if (!pixels) {
        return 0;
    }
    *out = pixels;
    return 1;
}

void kubrick_free(unsigned char *ptr) {
    free(ptr);
}

void kubrick_webp_free(unsigned char *ptr) {
    WebPFree(ptr);
}
