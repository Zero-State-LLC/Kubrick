#include <torch/torch.h>
#include <cstdint>
#include <cstring>
#include <fstream>
#include <map>
#include <string>
#include <vector>

namespace {

constexpr int kHidden = 384;
constexpr int kHeads = 6;
constexpr int kHeadDim = 64;
constexpr int kLayers = 12;
constexpr int kPatch = 14;
constexpr int kMlp = 1536;

std::map<std::string, torch::Tensor> g_weights;
bool g_loaded = false;

std::string slurp(const char *path) {
    std::ifstream in(path, std::ios::binary);
    return std::string((std::istreambuf_iterator<char>(in)), std::istreambuf_iterator<char>());
}

bool parse_shape(const std::string &text, size_t at, std::vector<int64_t> &shape, size_t &end) {
    auto open = text.find('[', at);
    auto close = text.find(']', open);
    if (open == std::string::npos || close == std::string::npos) {
        return false;
    }
    shape.clear();
    size_t i = open + 1;
    while (i < close) {
        while (i < close && (text[i] == ' ' || text[i] == ',')) {
            i++;
        }
        if (i >= close) {
            break;
        }
        shape.push_back(std::stoll(text.substr(i)));
        while (i < close && text[i] != ',') {
            i++;
        }
    }
    end = close;
    return true;
}

bool load_safetensors(const char *path) {
    std::string bytes = slurp(path);
    if (bytes.size() < 8) {
        return false;
    }
    uint64_t header_len = 0;
    std::memcpy(&header_len, bytes.data(), 8);
    if (bytes.size() < 8 + header_len) {
        return false;
    }
    std::string header = bytes.substr(8, header_len);
    const char *data = bytes.data() + 8 + header_len;
    size_t data_len = bytes.size() - 8 - header_len;
    size_t pos = 0;
    g_weights.clear();
    while (true) {
        auto key_start = header.find('"', pos);
        if (key_start == std::string::npos) {
            break;
        }
        auto key_end = header.find('"', key_start + 1);
        if (key_end == std::string::npos) {
            break;
        }
        std::string key = header.substr(key_start + 1, key_end - key_start - 1);
        pos = key_end + 1;
        if (key == "__metadata__") {
            auto next = header.find("\"", pos);
            // skip metadata object by jumping to its closing brace roughly
            auto brace = header.find('}', pos);
            pos = brace == std::string::npos ? header.size() : brace + 1;
            continue;
        }
        auto dtype_at = header.find("\"dtype\"", pos);
        auto shape_at = header.find("\"shape\"", pos);
        auto offset_at = header.find("\"data_offsets\"", pos);
        if (dtype_at == std::string::npos || shape_at == std::string::npos || offset_at == std::string::npos) {
            return false;
        }
        if (header.find("F32", dtype_at) > shape_at) {
            return false;
        }
        std::vector<int64_t> shape;
        size_t shape_end = 0;
        if (!parse_shape(header, shape_at, shape, shape_end)) {
            return false;
        }
        std::vector<int64_t> offsets;
        size_t offset_end = 0;
        if (!parse_shape(header, offset_at, offsets, offset_end) || offsets.size() != 2) {
            return false;
        }
        if (offsets[1] < offsets[0] || (size_t)offsets[1] > data_len) {
            return false;
        }
        auto tensor = torch::from_blob(
            const_cast<char *>(data + offsets[0]),
            shape,
            torch::kFloat32).clone();
        g_weights[key] = tensor;
        pos = offset_end + 1;
    }
    return !g_weights.empty();
}

torch::Tensor W(const std::string &name) {
    return g_weights.at(name);
}

torch::Tensor linear(const torch::Tensor &x, const std::string &prefix) {
    return torch::linear(x, W(prefix + ".weight"), W(prefix + ".bias"));
}

torch::Tensor layer_norm(const torch::Tensor &x, const std::string &prefix) {
    return torch::layer_norm(x, {kHidden}, W(prefix + ".weight"), W(prefix + ".bias"), 1e-6);
}

torch::Tensor interpolate_pos(int height, int width) {
    auto pos = W("embeddings.position_embeddings");
    int patches = (height / kPatch) * (width / kPatch);
    int positions = (int)pos.size(1) - 1;
    if (patches == positions && height == width) {
        return pos;
    }
    int src = (int)std::lround(std::sqrt((double)positions));
    auto cls = pos.slice(1, 0, 1);
    auto patch = pos.slice(1, 1).reshape({1, src, src, kHidden}).permute({0, 3, 1, 2});
    patch = torch::nn::functional::interpolate(
        patch,
        torch::nn::functional::InterpolateFuncOptions()
            .size(std::vector<int64_t>{height / kPatch, width / kPatch})
            .mode(torch::kBicubic)
            .align_corners(false));
    patch = patch.permute({0, 2, 3, 1}).reshape({1, patches, kHidden});
    return torch::cat({cls, patch}, 1);
}

torch::Tensor attention(const torch::Tensor &hidden, const std::string &prefix) {
    auto q = linear(hidden, prefix + ".attention.attention.query");
    auto k = linear(hidden, prefix + ".attention.attention.key");
    auto v = linear(hidden, prefix + ".attention.attention.value");
    int64_t tokens = hidden.size(1);
    q = q.view({1, tokens, kHeads, kHeadDim}).transpose(1, 2);
    k = k.view({1, tokens, kHeads, kHeadDim}).transpose(1, 2);
    v = v.view({1, tokens, kHeads, kHeadDim}).transpose(1, 2);
    auto ctx = torch::scaled_dot_product_attention(q, k, v);
    ctx = ctx.transpose(1, 2).reshape({1, tokens, kHidden});
    return linear(ctx, prefix + ".attention.output.dense");
}

}  // namespace

extern "C" int kubrick_dinov2_load(const char *path) {
    try {
        if (!load_safetensors(path)) {
            return 0;
        }
        g_loaded = true;
        return 1;
    } catch (...) {
        return 0;
    }
}

extern "C" int kubrick_dinov2_embed(const float *pixels, float *out) {
    if (!g_loaded) {
        return 0;
    }
    try {
        torch::NoGradGuard guard;
        auto image = torch::from_blob(const_cast<float *>(pixels), {1, 3, 224, 224}, torch::kFloat32).clone();
        auto patches = torch::conv2d(
            image,
            W("embeddings.patch_embeddings.projection.weight"),
            W("embeddings.patch_embeddings.projection.bias"),
            {kPatch, kPatch});
        patches = patches.flatten(2).transpose(1, 2);
        auto cls = W("embeddings.cls_token").expand({1, 1, kHidden});
        auto hidden = torch::cat({cls, patches}, 1);
        hidden = hidden + interpolate_pos(224, 224);
        for (int layer = 0; layer < kLayers; layer++) {
            std::string prefix = "encoder.layer." + std::to_string(layer);
            auto residual = hidden;
            hidden = layer_norm(hidden, prefix + ".norm1");
            hidden = attention(hidden, prefix);
            hidden = hidden * W(prefix + ".layer_scale1.lambda1");
            hidden = hidden + residual;
            residual = hidden;
            hidden = layer_norm(hidden, prefix + ".norm2");
            hidden = linear(hidden, prefix + ".mlp.fc1");
            hidden = torch::gelu(hidden);
            hidden = linear(hidden, prefix + ".mlp.fc2");
            hidden = hidden * W(prefix + ".layer_scale2.lambda1");
            hidden = hidden + residual;
        }
        hidden = layer_norm(hidden, "layernorm");
        auto cls_out = hidden.index({0, 0}).contiguous();
        std::memcpy(out, cls_out.data_ptr<float>(), kHidden * sizeof(float));
        return 1;
    } catch (...) {
        return 0;
    }
}
