#include <torch/torch.h>
#include <cstdint>
#include <cstring>

extern "C" int kubrick_resize_bicubic(const unsigned char *src, int width, int height,
                                      int out_w, int out_h, unsigned char *dst) {
    try {
        auto input = torch::from_blob(const_cast<unsigned char *>(src), {1, height, width, 3}, torch::kUInt8)
                         .permute({0, 3, 1, 2})
                         .contiguous();
        auto resized = torch::nn::functional::interpolate(
            input,
            torch::nn::functional::InterpolateFuncOptions()
                .size(std::vector<int64_t>{out_h, out_w})
                .mode(torch::kBicubic)
                .align_corners(false)
                .antialias(true));
        resized = resized.permute({0, 2, 3, 1}).contiguous();
        if (resized.scalar_type() != torch::kUInt8) {
            resized = resized.round().clamp(0, 255).to(torch::kUInt8).contiguous();
        }
        std::memcpy(dst, resized.data_ptr<unsigned char>(), (size_t)out_w * (size_t)out_h * 3);
        return 1;
    } catch (...) {
        return 0;
    }
}
