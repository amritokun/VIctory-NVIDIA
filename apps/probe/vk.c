#include <string.h>
#include <windows.h>
#include <stdio.h>
#include <stdint.h>
typedef int VkResult; typedef uint32_t u32; typedef uint64_t u64; typedef uint32_t VkFlags; typedef VkFlags VkBufferUsageFlags;
typedef void* VkInstance; typedef void* VkPhysicalDevice; typedef void* VkDevice; typedef void* VkBuffer;
/* minimal structs */
typedef struct { u32 sType; const void* pNext; const char* pApplicationName; u32 applicationVersion; const char* pEngineName; u32 engineVersion; u32 apiVersion; } VkApplicationInfo;
typedef struct { u32 sType; const void* pNext; VkFlags flags; const void* pApplicationInfo; u32 enabledLayerCount; const char** ppEnabledLayerNames; u32 enabledExtensionCount; const char** ppEnabledExtensionNames; } VkInstanceCreateInfo;
typedef struct { char extensionName[256]; u32 specVersion; } VkExtensionProperties;
typedef struct { u32 sType; void* pNext; VkFlags flags; u32 queueFamilyIndexCount; const u32* pQueueFamilyIndices; } VkDeviceCreateInfo;
/* external buffer props */
typedef struct { u32 sType; const void* pNext; VkBuffer buffer; } VkBufferCreateInfo_base;
typedef struct {
  VkBufferUsageFlags usage; VkBufferCreateInfo_base buffer;
  u32 handleType;
} VkPhysicalDeviceExternalBufferInfo;
typedef struct { VkFlags externalMemoryFeatures; VkFlags exportFromImportedHandleTypes; VkFlags compatibleHandleTypes; } VkExternalMemoryProperties;
typedef struct { VkFlags dedicatedOnly; } VkExternalBufferProperties;
typedef struct { u32 sType; void* pNext; VkExternalMemoryProperties externalMemoryProperties; } VkExternalBufferPropertiesFull;
typedef struct { u32 memoryTypeCount; u32 memoryTypes[32]; u32 memoryHeapCount; u64 memoryHeaps[32]; } VkPhysicalDeviceMemoryProperties_stub;

int main(){
  HMODULE vk = LoadLibraryA("vulkan-1.dll");
  if(!vk){ printf("no vulkan-1.dll\n"); return 1; }
  typedef VkResult(*PFN_CI)(const VkInstanceCreateInfo*, void*, VkInstance*);
  typedef VkResult(*PFN_EPD)(VkInstance, u32*, VkPhysicalDevice*);
  typedef VkResult(*PFN_EDE)(VkPhysicalDevice, const char*, u32*, VkExtensionProperties*);
  typedef void(*PFN_MP)(VkPhysicalDevice, void*);
  typedef void(*PFN_EBP)(VkPhysicalDevice, const VkPhysicalDeviceExternalBufferInfo*, VkExternalBufferPropertiesFull*);
  PFN_CI create = (PFN_CI)GetProcAddress(vk,"vkCreateInstance");
  PFN_EPD pd = (PFN_EPD)GetProcAddress(vk,"vkEnumeratePhysicalDevices");
  PFN_EDE ede = (PFN_EDE)GetProcAddress(vk,"vkEnumerateDeviceExtensionProperties");
  PFN_MP mp = (PFN_MP)GetProcAddress(vk,"vkGetPhysicalDeviceMemoryProperties");
  PFN_EBP ebp = (PFN_EBP)GetProcAddress(vk,"vkGetPhysicalDeviceExternalBufferProperties");
  VkApplicationInfo ai = {0}; ai.sType=0; ai.apiVersion=(1u<<22)|(1u<<12);
  VkInstanceCreateInfo ci = {0}; ci.sType=1; ci.pApplicationInfo=&ai;
  VkInstance inst=0; if(create(&ci,0,&inst)){printf("createInstance fail\n");return 1;}
  u32 n=0; pd(inst,&n,0); VkPhysicalDevice devs[8]; pd(inst,&n,devs); if(!n){printf("no device\n");return 1;}
  VkPhysicalDevice p0=devs[0];
  /* device extensions */
  u32 ec=0; ede(p0,0,&ec,0); printf("device extensions: %u\n", ec);
  VkExtensionProperties exts[512]; if(ec>512)ec=512; ede(p0,0,&ec,exts);
  for(u32 i=0;i<ec;i++){
    const char*e=exts[i].extensionName;
    if(strstr(e,"map_memory")||strstr(e,"external_memory")||strstr(e,"external_semaphore")||strstr(e,"external_fence")||strstr(e,"d3d12"))
      printf("  EXT %s (v%u)\n", e, exts[i].specVersion);
  }
  /* memory types: DEVICE_LOCAL|HOST_VISIBLE */
  struct { u32 memoryTypeCount; struct { VkFlags propertyFlags; u32 heapIndex; } memoryTypes[32]; u32 heapCount; struct { u64 size; VkFlags flags; } heaps[16]; } memp={0};
  if(mp){ mp(p0,&memp); printf("memory types: %u\n", memp.memoryTypeCount);
    int found=0;
    for(u32 i=0;i<memp.memoryTypeCount;i++){ VkFlags f=memp.memoryTypes[i].propertyFlags;
      if((f&1)&&(f&2)){ printf("  Type %u: DEVICE_LOCAL|HOST_VISIBLE flags=0x%x heap=%u\n", i, f, memp.memoryTypes[i].heapIndex); found++; } }
    if(!found) printf("  (none DEVICE_LOCAL+HOST_VISIBLE)\n");
  }
  /* external buffer handle types: D3D12_HEAP=0x200?, RESOURCE=0x400? spec values */
  /* VK_EXTERNAL_MEMORY_HANDLE_TYPE_D3D12_HEAP_BIT_KHR = 0x00000400, D3D12_RESOURCE=0x00000800 */
  if(ebp){ u32 types[2]={0x00000400,0x00000800}; const char*names[2]={"D3D12_HEAP","D3D12_RESOURCE"};
    for(int t=0;t<2;t++){
      struct { u32 sType; const void* pNext; u64 usage; struct{ u32 sType; const void* pNext; VkFlags flags; u64 size; VkFlags usage2; u32 sharingMode; u32 qfCount; const u32*pqf;} buffer; u32 handleType; } info={0};
      info.sType=1000071000; /* VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_EXTERNAL_BUFFER_INFO */ info.buffer.size=65536; info.handleType=types[t];
      VkExternalBufferPropertiesFull prop={0}; prop.sType=1000071001;
      ebp(p0,(void*)&info,&prop);
      printf("  handle %s(0x%x): features=0x%x exportable=%d importable=%d\n", names[t], types[t],
        prop.externalMemoryProperties.externalMemoryFeatures,
        (prop.externalMemoryProperties.externalMemoryFeatures&4)!=0,
        (prop.externalMemoryProperties.externalMemoryFeatures&8)!=0);
    }
  } else printf("no vkGetPhysicalDeviceExternalBufferProperties\n");
  return 0;
}
