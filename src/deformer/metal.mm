// Native FP32 DeFormer attention and feed-forward layers. See LICENSE-DeFormer.txt.
#import <MetalPerformanceShadersGraph/MetalPerformanceShadersGraph.h>
#include <cmath>

using Tensor = MPSGraphTensor *;
using Buffer = id<MTLBuffer>;
static constexpr auto fp = MPSDataTypeFloat32;

// One graph per sequence shape. The worker processes windows serially.
// Reuse allocations and graph compilation across layers and audio windows.
struct Plan {
    MPSGraph *g = [MPSGraph new];
    NSMutableDictionary *feeds = [NSMutableDictionary new];
    NSMutableArray<id<MTLBuffer>> *buffers = [NSMutableArray new];
    NSDictionary *results;
    Buffer result;
    const float *lastLayer = nullptr;
    id<MTLDevice> device;

    Tensor input(MPSShape *shape) {
        NSUInteger bytes = sizeof(float);
        for (NSNumber *n in shape) bytes *= n.unsignedIntegerValue;
        Buffer buf = [device newBufferWithLength:bytes options:MTLResourceStorageModeShared];
        [buffers addObject:buf];
        Tensor t = [g placeholderWithShape:shape dataType:fp name:nil];
        feeds[t] = [[MPSGraphTensorData alloc] initWithMTLBuffer:buf shape:shape dataType:fp];
        return t;
    }
    Tensor scalar(double x) { return [g constantWithScalar:x dataType:fp]; }
    Tensor add(Tensor a, Tensor b) { return [g additionWithPrimaryTensor:a secondaryTensor:b name:nil]; }
    Tensor mul(Tensor a, Tensor b) { return [g multiplicationWithPrimaryTensor:a secondaryTensor:b name:nil]; }
    Tensor norm(Tensor x, int d) {
        Tensor gamma = input(@[@(d)]);
        Tensor beta = input(@[@(d)]);
        Tensor m = [g meanOfTensor:x axes:@[@1] name:nil];
        Tensor v = [g varianceOfTensor:x meanTensor:m axes:@[@1] name:nil];
        return [g normalizationWithTensor:x meanTensor:m varianceTensor:v gammaTensor:gamma
                               betaTensor:beta epsilon:1e-5f name:nil];
    }
    Tensor linear(Tensor x, int in, int out) {
        Tensor w = input(@[@(out),@(in)]);
        Tensor wt = [g transposeTensor:w dimension:0 withDimension:1 name:nil];
        return add([g matrixMultiplicationWithPrimaryTensor:x secondaryTensor:wt name:nil],
                   input(@[@(out)]));
    }
    // Normalize each head, then rotate adjacent channel pairs using Rust's FIS-RoPE tables.
    Tensor rotate(Tensor x, Tensor scale, Tensor cs, Tensor sn) {
        Tensor power = [g meanOfTensor:mul(x,x) axes:@[@3] name:nil];
        Tensor inv = [g reciprocalSquareRootWithTensor:add(power,scalar(1e-6)) name:nil];
        Tensor z = mul(mul(x,inv),scale);
        NSArray *pair = [g splitTensor:[g reshapeTensor:z withShape:@[@(-1),@32,@2] name:nil]
                             numSplits:2 axis:2 name:nil];
        Tensor u = mul(pair[0],cs), v = mul(pair[1],sn);
        Tensor a = [g subtractionWithPrimaryTensor:u secondaryTensor:v name:nil];
        Tensor b = add(mul(pair[1],cs),mul(pair[0],sn));
        return [g reshapeTensor:[g concatTensors:@[a,b] dimension:2 name:nil] withShape:x.shape name:nil];
    }
    void build(id<MTLDevice> dev, int batch, int t, int d, bool mlp) {
        device = dev;
        MPSShape *shape = @[@(batch*t),@(d)];
        Tensor x = input(shape);
        Tensor qkv = linear(norm(x,d),d,3*d);
        Tensor qs = input(@[@64]), ks = input(@[@64]);
        // Broadcast one rotary table over all heads and independent sequences.
        auto table = [&]() {
            Tensor p = input(@[@1,@(t),@1,@32]);
            Tensor full = [g broadcastTensor:p toShape:@[@(batch),@(t),@(d/64),@32] name:nil];
            return [g reshapeTensor:full withShape:@[@(-1),@32,@1] name:nil];
        };
        Tensor cs = table(), sn = table();
        NSArray *parts = [g splitTensor:qkv numSplits:3 axis:1 name:nil];
        auto heads = [&](int i) {
            Tensor z = [g reshapeTensor:parts[i] withShape:@[@(batch),@(t),@(d/64),@64] name:nil];
            if (i < 2) z = rotate(z,i ? ks : qs,cs,sn);
            return [g transposeTensor:z dimension:1 withDimension:2 name:nil];
        };
        Tensor att = [g scaledDotProductAttentionWithQueryTensor:heads(0) keyTensor:heads(1)
                         valueTensor:heads(2) maskTensor:nil scale:0.125f name:nil];
        Tensor joined = [g reshapeTensor:[g transposeTensor:att dimension:1 withDimension:2 name:nil]
                              withShape:shape name:nil];
        Tensor y = add(x,linear(joined,d,d));
        if (mlp) {
            Tensor z = linear(norm(y,d),d,4*d);
            Tensor erf = [g erfWithTensor:mul(z,scalar(M_SQRT1_2)) name:nil];
            Tensor gelu = mul(mul(z,scalar(0.5)),add(scalar(1),erf));
            y = add(y,linear(gelu,4*d,d));
        }
        result = [device newBufferWithLength:buffers[0].length options:MTLResourceStorageModeShared];
        results = @{y:[[MPSGraphTensorData alloc] initWithMTLBuffer:result shape:shape dataType:fp]};
    }
};

extern "C" bool musicus_metal_available() {
    @autoreleasepool {
        return NSProcessInfo.processInfo.operatingSystemVersion.majorVersion >= 15
            && [MTLCreateSystemDefaultDevice() newCommandQueue] != nil;
    }
}

// A failed batch never changes the caller's input. Rust retries it on CPU.
extern "C" bool musicus_metal(float *x, int rows, int t, int d,
                               const float *const *args, const size_t *sizes) {
    if (NSProcessInfo.processInfo.operatingSystemVersion.majorVersion >= 15) {
        @autoreleasepool {
            @try {
                static id<MTLCommandQueue> queue = [MTLCreateSystemDefaultDevice() newCommandQueue];
                if (!queue) return false;
                static Plan plans[4];
                int idx = t == 2088 ? 0 : t == 2232 ? 1 : d == 768 ? 2 : 3;
                Plan &p = plans[idx];
                if (!p.results) {
                    fprintf(stderr,"DeFormer Metal: %s, %d x %d\n",queue.device.name.UTF8String,t,d);
                    p.build(queue.device,idx < 2 ? 3 : 16,t,d,idx != 0);
                }
                size_t bytes = rows*t*d*sizeof(float);
                if (bytes > p.result.length || p.buffers.count != (idx ? 17 : 11)) return false;
                if (p.lastLayer != args[0]) {
                    for (NSUInteger i = 1; i < p.buffers.count; ++i) {
                        Buffer b = p.buffers[i];
                        if (sizes[i-1]*sizeof(float) != b.length) return false;
                        memcpy(b.contents,args[i-1],b.length);
                    }
                    p.lastLayer = args[0];
                }
                memcpy(p.buffers[0].contents,x,bytes);
                [p.g runWithMTLCommandQueue:queue feeds:p.feeds targetOperations:nil resultsDictionary:p.results];
                memcpy(x,p.result.contents,bytes);
                return true;
            } @catch (NSException *ex) {
                fprintf(stderr,"DeFormer Metal: %s\n",ex.reason.UTF8String);
            }
        }
    }
    return false;
}
