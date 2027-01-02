//! Minimal effect graph nodes for `CompositionEffectFactory`: the compositor only needs to be
//! told which Direct2D effect it is and what its properties are.
use windows::core::*;
use windows::Foundation::{IPropertyValue, PropertyValue};
use windows::Graphics::Effects::{IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectSource_Impl, IGraphicsEffect_Impl};
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::System::WinRT::Graphics::Direct2D::*;

pub enum Value {
    F32(f32),
    F32s([f32; 4]),
    U32(u32),
    Bool(bool),
}

#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
pub struct Effect {
    id: GUID,
    /// For what is animated of it, and which place in which value that is.
    name: HSTRING,
    named: &'static [(&'static str, u32, GRAPHICS_EFFECT_PROPERTY_MAPPING)],
    values: Vec<Value>,
    sources: Vec<IGraphicsEffectSource>,
}

impl Effect {
    pub fn saturation(source: IGraphicsEffectSource, amount: f32) -> IGraphicsEffect {
        Self::plain(CLSID_D2D1Saturation, vec![Value::F32(amount)], source)
    }
    /// `low + reach × v ^ bend` for red, green and blue.
    pub fn veil(source: IGraphicsEffectSource, v: smooth_shapes::color::Veil) -> IGraphicsEffect {
        let channel = || [Value::F32(v.reach), Value::F32(v.bend), Value::F32(v.low), Value::Bool(false)];
        let alpha = [Value::F32(1.0), Value::F32(1.0), Value::F32(0.0), Value::Bool(true)];
        // The last one: nothing beyond black and white.
        let values = channel().into_iter().chain(channel()).chain(channel()).chain(alpha).chain([Value::Bool(true)]).collect();
        Self::plain(CLSID_D2D1GammaTransfer, values, source)
    }
    fn plain(id: GUID, values: Vec<Value>, source: IGraphicsEffectSource) -> IGraphicsEffect {
        Effect { id, name: HSTRING::new(), named: &[], values, sources: vec![source] }.into()
    }
    /// So much of the one plus so much of the other: `mix.Source1Amount` and `mix.Source2Amount`, both to be animated.
    pub fn mix(a: IGraphicsEffectSource, b: IGraphicsEffectSource) -> IGraphicsEffect {
        Self::sum("mix", a, b, [1.0, 0.0])
    }
    /// The same where there are several of them: each has a name, and what it begins with.
    pub fn sum(name: &str, a: IGraphicsEffectSource, b: IGraphicsEffectSource, parts: [f32; 2]) -> IGraphicsEffect {
        const NAMED: &[(&str, u32, GRAPHICS_EFFECT_PROPERTY_MAPPING)] =
            &[("Source1Amount", 0, GRAPHICS_EFFECT_PROPERTY_MAPPING_VECTORY), ("Source2Amount", 0, GRAPHICS_EFFECT_PROPERTY_MAPPING_VECTORZ)];
        // Coefficients (both multiplied, each alone, a constant), and no clamping: none of it leaves the range.
        let values = vec![Value::F32s([0.0, parts[0], parts[1], 0.0]), Value::Bool(false)];
        Effect { id: CLSID_D2D1ArithmeticComposite, name: name.into(), named: NAMED, values, sources: vec![a, b] }.into()
    }
    pub fn blur(source: IGraphicsEffectSource, sigma: f32) -> IGraphicsEffect {
        // Deviation, optimisation (balanced), border (hard: no transparent edge creeping in).
        Self::plain(CLSID_D2D1GaussianBlur, vec![Value::F32(sigma), Value::U32(1), Value::U32(1)], source)
    }
}

impl IGraphicsEffect_Impl for Effect_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(self.name.clone())
    }
    fn SetName(&self, _: &HSTRING) -> Result<()> {
        Ok(())
    }
}
impl IGraphicsEffectSource_Impl for Effect_Impl {}
impl IGraphicsEffectD2D1Interop_Impl for Effect_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(self.id)
    }
    // The interface says what this looks like, and the compositor is the only one who calls it.
    #[allow(clippy::not_unsafe_ptr_arg_deref)]
    fn GetNamedPropertyMapping(&self, name: &PCWSTR, i: *mut u32, how: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING) -> Result<()> {
        // SAFETY: the compositor asks with a string that ends, and with room for both answers.
        unsafe {
            let name = name.to_string().unwrap_or_default();
            let (_, at, map) = self.named.iter().find(|n| n.0 == name).ok_or(Error::from(E_INVALIDARG))?;
            (*i, *how) = (*at, *map);
        }
        Ok(())
    }
    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(self.values.len() as u32)
    }
    fn GetProperty(&self, i: u32) -> Result<IPropertyValue> {
        match self.values.get(i as usize) {
            Some(Value::F32(v)) => PropertyValue::CreateSingle(*v)?.cast(),
            Some(Value::F32s(v)) => PropertyValue::CreateSingleArray(v)?.cast(),
            Some(Value::Bool(v)) => PropertyValue::CreateBoolean(*v)?.cast(),
            Some(Value::U32(v)) => PropertyValue::CreateUInt32(*v)?.cast(),
            None => Err(E_INVALIDARG.into()),
        }
    }
    fn GetSource(&self, i: u32) -> Result<IGraphicsEffectSource> {
        self.sources.get(i as usize).cloned().ok_or(E_INVALIDARG.into())
    }
    fn GetSourceCount(&self) -> Result<u32> {
        Ok(self.sources.len() as u32)
    }
}
